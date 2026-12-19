//! Fused mono WaveNet for ARM64. A row holds one sample, grouped by four
//! channels. Matrices are packed once in tap/input/output order. All storage
//! and the settled state are prepared before the audio thread sees a model.
use nam_rs::{ActivationSpec, GatingMode, LayerArrayConfig, ModelConfig, NamModel};
use std::arch::aarch64::*;

type V = float32x4_t;
type Row<const G: usize> = [V; G];
const BLOCK: usize = 128;

#[inline(always)]
fn splat(x: f32) -> V {
    // SAFETY: NEON is required by the module cfg. Use a native broadcast.
    unsafe { vdupq_n_f32(x) }
}

#[inline(always)]
fn pack(v: [f32; 4]) -> V {
    // SAFETY: a four-lane NEON register has the layout of four consecutive f32s.
    unsafe { std::mem::transmute(v) }
}

fn take_row<const G: usize>(w: &mut &[f32]) -> Option<Row<G>> {
    let v = w.split_off(..4 * G)?;
    Some(std::array::from_fn(|i| {
        pack(std::array::from_fn(|j| v[i * 4 + j]))
    }))
}

#[derive(Clone, Copy)]
enum Activation {
    Tanh,
    Fast,
    Leaky(f32),
}

impl Activation {
    fn parse(spec: &ActivationSpec) -> Option<Self> {
        let ActivationSpec::Named {
            name,
            negative_slope,
            ..
        } = spec
        else {
            return None;
        };
        match name.as_str() {
            "Tanh" => Some(Self::Tanh),
            "Fasttanh" => Some(Self::Fast),
            "LeakyReLU" => Some(Self::Leaky(negative_slope.unwrap_or(0.01))),
            _ => None,
        }
    }

    // NEON adaptation of the activation equations in nam-rs 0.5.1
    // (MIT, see LICENSE-nam-rs). Keep its FMA order for reference parity.
    #[inline]
    #[target_feature(enable = "neon")]
    fn apply(self, x: V) -> V {
        let a = vabsq_f32(x);
        match self {
            Self::Leaky(s) => vbslq_f32(vcgtq_f32(x, splat(0.)), x, vmulq_n_f32(x, s)),
            Self::Fast => {
                let c = splat(2.455_507_5);
                let d = splat(2.445_066_5);
                let xx = vmulq_f32(x, x);
                let p = vaddq_f32(splat(0.893_229_84), vmulq_n_f32(a, 0.821_226_66));
                let num = vaddq_f32(vaddq_f32(c, vmulq_f32(c, a)), vmulq_f32(p, xx));
                let q = vaddq_f32(x, vmulq_f32(vmulq_n_f32(x, 0.814_642_7), a));
                vdivq_f32(
                    vmulq_f32(x, num),
                    vaddq_f32(d, vmulq_f32(vaddq_f32(d, xx), vabsq_f32(q))),
                )
            }
            Self::Tanh => {
                let y = vminq_f32(vaddq_f32(a, a), splat(18.));
                let round = splat(12_582_912.);
                let shifted = vaddq_f32(round, vmulq_n_f32(y, std::f32::consts::LOG2_E));
                let n = vsubq_f32(shifted, round);
                let r = vfmaq_n_f32(vfmsq_n_f32(y, n, 355. / 512.), n, 2.121_944_4e-4);
                let bits = vaddq_u32(vreinterpretq_u32_f32(shifted), vdupq_n_u32(127));
                let scale = vreinterpretq_f32_u32(vshlq_n_u32::<23>(bits));
                let mut p = splat(1. / 5040.);
                for b in [1. / 720., 1. / 120., 1. / 24., 1. / 6., 0.5, 1.] {
                    p = vfmaq_f32(splat(b), p, r);
                }
                let e = vfmaq_f32(vsubq_f32(scale, splat(1.)), scale, vmulq_f32(p, r));
                vbslq_f32(
                    vdupq_n_u32(1 << 31),
                    x,
                    vdivq_f32(e, vaddq_f32(e, splat(2.))),
                )
            }
        }
    }
}

// One dense matrix per tap. The innermost loop runs over the same input
// channel at T consecutive times, keeping the output tile in registers.
type Matrix<const I: usize, const O: usize> = [[Row<O>; 4]; I];

fn matrices<const I: usize, const O: usize>(w: &mut &[f32], k: usize) -> Option<Vec<Matrix<I, O>>> {
    let v = w.split_off(..I * O * 16 * k)?;
    let mut weights = vec![[[[splat(0.); O]; 4]; I]; k];
    for (tap, m) in weights.iter_mut().enumerate() {
        for (g, group) in m.iter_mut().enumerate() {
            for (j, col) in group.iter_mut().enumerate() {
                for (h, out) in col.iter_mut().enumerate() {
                    *out = pack(std::array::from_fn(|l| {
                        v[((h * 4 + l) * I * 4 + g * 4 + j) * k + tap]
                    }));
                }
            }
        }
    }
    Some(weights)
}

#[inline]
#[target_feature(enable = "neon")]
fn multiply<const I: usize, const O: usize, const T: usize>(
    out: &mut [Row<O>; T],
    m: &Matrix<I, O>,
    x: &[Row<I>; T],
) {
    for (g, group) in m.iter().enumerate() {
        // Update the entire tile with one input lane before moving to
        // the next. This reuses the weights and keeps independent FMAs
        // in flight without reordering any individual dot product.
        macro_rules! lane {
            ($j:literal) => {
                for t in 0..T {
                    let src = x[t][g];
                    for h in 0..O {
                        out[t][h] = vfmaq_laneq_f32::<$j>(out[t][h], group[$j][h], src);
                    }
                }
            };
        }
        lane!(0);
        lane!(1);
        lane!(2);
        lane!(3);
    }
}

// Only the valid samples advance history, even when a final tile is padded.
struct History<const G: usize> {
    rows: Vec<Row<G>>,
    past: usize,
    base: usize,
    resting: Row<G>,
}

impl<const G: usize> History<G> {
    fn new(past: usize) -> Self {
        let zero = [splat(0.); G];
        // Slide over the history in place. Bound extra storage even for
        // large dilations, and compact only when a full tile no longer fits.
        Self {
            rows: vec![zero; past + BLOCK + past.min(4 * BLOCK)],
            base: 0,
            past,
            resting: zero,
        }
    }
    fn current(&mut self, len: usize) -> &mut [Row<G>] {
        let i = self.base + self.past;
        &mut self.rows[i..i + len]
    }
    fn window(&self) -> &[Row<G>] {
        &self.rows[self.base..]
    }
    fn advance(&mut self, n: usize) {
        self.base += n;
        if self.base + self.past + BLOCK > self.rows.len() {
            self.rows.copy_within(self.base..self.base + self.past, 0);
            self.base = 0;
        }
    }
    fn settle(&mut self) {
        self.resting = self.rows[self.base];
    }
    fn reset(&mut self) {
        self.base = 0;
        self.rows[..self.past].fill(self.resting);
    }
}

struct Layer<const G: usize> {
    taps: Vec<Matrix<G, G>>,
    dilation: usize,
    bias: Row<G>,
    condition: Row<G>,
    activation: Activation,
    project: Matrix<G, G>,
    shift: Row<G>,
    history: History<G>,
}

impl<const G: usize> Layer<G> {
    fn parse(a: &LayerArrayConfig, w: &mut &[f32], i: usize) -> Option<Self> {
        let k = a.kernel_sizes[i];
        let dilation = a.dilations[i];
        Some(Self {
            taps: matrices(w, k)?,
            dilation,
            bias: take_row(w)?,
            condition: take_row(w)?,
            activation: Activation::parse(&a.activations[i])?,
            project: matrices(w, 1)?.pop()?,
            shift: take_row(w)?,
            history: History::new((k - 1) * dilation),
        })
    }

    #[target_feature(enable = "neon")]
    fn run<const T: usize>(
        &mut self,
        x: &mut [Row<G>],
        head: &mut [Row<G>],
        input: &[f32],
        n: usize,
        residual: bool,
    ) {
        let activation = self.activation;
        // Separate convolution, activation and projection so their
        // constants and accumulators do not compete for NEON registers.
        // The destination doubles as scratch for the first two passes.
        let src = self.history.window();
        let cur = &src[self.history.past..];
        for (i, x) in x.as_chunks_mut::<T>().0.iter_mut().enumerate() {
            let pos = i * T;
            let mut z = [self.bias; T];
            for (k, m) in self.taps.iter().enumerate() {
                let offset = pos + k * self.dilation;
                let tile = src[offset..].first_chunk::<T>().unwrap();
                multiply(&mut z, m, tile);
            }
            *x = z;
        }
        for ((row, h), &s) in x.iter_mut().zip(head).zip(input) {
            for (g, v) in row.iter_mut().enumerate() {
                let c = vmulq_n_f32(self.condition[g], s);
                *v = activation.apply(vaddq_f32(*v, c));
                h[g] = vaddq_f32(h[g], *v);
            }
        }
        if residual {
            for (x, prev) in x
                .as_chunks_mut::<T>()
                .0
                .iter_mut()
                .zip(cur.as_chunks::<T>().0)
            {
                let mut skip = [self.shift; T];
                multiply(&mut skip, &self.project, x);
                for t in 0..T {
                    for g in 0..G {
                        x[t][g] = vaddq_f32(prev[t][g], skip[t][g]);
                    }
                }
            }
        }
        self.history.advance(n);
    }
}

// A supported array maps either 1→8→1, or 1→16→8 followed by 16→8→1.
// Reject any additional operation, even if the flat weight count matches.
fn supported(a: &LayerArrayConfig, input: usize, channels: usize, head: usize) -> bool {
    (a.input_size, a.channels, a.head_size) == (input, channels, head)
        && a.condition_size == 1
        && a.bottleneck == channels
        && a.groups_input == 1
        && a.groups_input_mixin == 1
        && a.layer1x1.active
        && a.layer1x1.groups == 1
        && !a.head1x1.active
        && (1..=64).contains(&a.dilations.len())
        && a.kernel_sizes.iter().all(|k| (1..=16).contains(k))
        && (1..=16).contains(&a.head_kernel_size)
        && a.head_dilation == 1
        && a.gating_modes.iter().all(|m| *m == GatingMode::None)
        && ![
            a.conv_pre_film,
            a.conv_post_film,
            a.input_mixin_pre_film,
            a.input_mixin_post_film,
            a.activation_pre_film,
            a.activation_post_film,
            a.layer1x1_post_film,
            a.head1x1_post_film,
        ]
        .iter()
        .any(|s| s.active)
}

struct Stack<const G: usize> {
    layers: Vec<Layer<G>>,
    x: Vec<Row<G>>,
    head: Vec<Row<G>>,
}

impl<const G: usize> Stack<G> {
    fn parse(a: &LayerArrayConfig, w: &mut &[f32]) -> Option<Self> {
        let layers = (0..a.dilations.len())
            .map(|i| Layer::parse(a, w, i))
            .collect::<Option<_>>()?;
        let x = vec![[splat(0.); G]; BLOCK];
        Some(Self {
            layers,
            head: x.clone(),
            x,
        })
    }
    fn current(&mut self, len: usize) -> &mut [Row<G>] {
        self.layers[0].history.current(len)
    }
    #[target_feature(enable = "neon")]
    fn start(&mut self, input: &[f32], weights: &Row<G>) {
        self.head[..input.len()].fill([splat(0.); G]);
        for (row, &s) in self.current(input.len()).iter_mut().zip(input) {
            *row = weights.map(|v| vmulq_n_f32(v, s));
        }
    }
    #[target_feature(enable = "neon")]
    fn run<const T: usize>(&mut self, input: &[f32], n: usize, last: bool) {
        let len = input.len();
        // Write each residual directly into the following layer's input
        // window. The current layer reads only its own immutable window.
        let mut layers = self.layers.iter_mut();
        let mut layer = layers.next().unwrap();
        for next in layers {
            layer.run::<T>(
                next.history.current(len),
                &mut self.head[..len],
                input,
                n,
                true,
            );
            layer = next;
        }
        layer.run::<T>(&mut self.x[..len], &mut self.head[..len], input, n, !last);
    }
}

enum Input {
    Mono(Row<2>),
    Wide(Box<Wide>),
}

struct Wide {
    input: Row<4>,
    stack: Stack<4>,
    head: Matrix<4, 2>,
    bias: Row<2>,
    project: Matrix<4, 2>,
}
impl Wide {
    #[target_feature(enable = "neon")]
    fn run(&mut self, input: &[f32], n: usize, next: &mut Stack<2>) {
        self.stack.start(input, &self.input);
        self.stack.run::<4>(input, n, false);
        for pos in (0..input.len()).step_by(8) {
            let mut x = [[splat(0.); 2]; 8];
            let mut head = [self.bias; 8];
            multiply(
                &mut x,
                &self.project,
                self.stack.x[pos..].first_chunk().unwrap(),
            );
            multiply(
                &mut head,
                &self.head,
                self.stack.head[pos..].first_chunk().unwrap(),
            );
            next.current(input.len())[pos..pos + 8].copy_from_slice(&x);
            next.head[pos..pos + 8].copy_from_slice(&head);
        }
    }
}

pub(in crate::dsp) struct Network {
    input: Input,
    stack: Stack<2>,
    head: Vec<Row<2>>,
    history: History<2>,
    bias: f32,
    scale: f32,
}

impl Network {
    pub(super) fn prepare(file: &NamModel, warm: usize) -> Option<Self> {
        let ModelConfig::WaveNet(cfg) = &file.config else {
            return None;
        };
        if cfg.in_channels != 1
            || cfg.condition_dsp.is_some()
            || cfg.post_stack_head.is_some()
            || warm > 65536
        {
            return None;
        }
        let mut w = &file.weights[..];
        let (input, last) = match &cfg.layers[..] {
            [last] if supported(last, 1, 8, 1) => (Input::Mono(take_row(&mut w)?), last),
            [a, last]
                if supported(a, 1, 16, 8)
                    && a.head_kernel_size == 1
                    && supported(last, 16, 8, 1) =>
            {
                let wide = Wide {
                    input: take_row(&mut w)?,
                    stack: Stack::parse(a, &mut w)?,
                    head: matrices(&mut w, 1)?.pop()?,
                    bias: if a.head_bias {
                        take_row(&mut w)?
                    } else {
                        [splat(0.); 2]
                    },
                    project: matrices(&mut w, 1)?.pop()?,
                };
                (Input::Wide(Box::new(wide)), last)
            }
            _ => return None,
        };
        let stack = Stack::parse(last, &mut w)?;
        let k = last.head_kernel_size;
        let weights = w.split_off(..8 * k)?;
        let head = (0..k)
            .map(|j| {
                std::array::from_fn(|g| pack(std::array::from_fn(|i| weights[(4 * g + i) * k + j])))
            })
            .collect();
        let bias = if last.head_bias {
            *w.split_off_first()?
        } else {
            0.
        };
        let &[scale] = w else { return None };
        let mut net = Self {
            input,
            stack,
            head,
            history: History::new(k - 1),
            bias,
            scale,
        };
        // Once the receptive field is filled with silence, each layer's
        // history is constant. Reset needs only one cached row per layer.
        for _ in 0..warm.div_ceil(BLOCK) {
            net.process(&mut [0.; BLOCK]);
        }
        net.histories(true);
        Some(net)
    }

    fn histories(&mut self, settle: bool) {
        fn visit<const G: usize>(h: &mut History<G>, settle: bool) {
            if settle {
                h.settle()
            } else {
                h.reset()
            }
        }
        if let Input::Wide(w) = &mut self.input {
            for layer in &mut w.stack.layers {
                visit(&mut layer.history, settle);
            }
        }
        for layer in &mut self.stack.layers {
            visit(&mut layer.history, settle);
        }
        visit(&mut self.history, settle);
    }

    pub(super) fn reset(&mut self) {
        self.histories(false);
    }

    pub(super) fn process(&mut self, data: &mut [f32]) {
        // SAFETY: this module is compiled only with AArch64 NEON enabled.
        unsafe { self.process_neon(data) }
    }

    #[target_feature(enable = "neon")]
    fn process_neon(&mut self, data: &mut [f32]) {
        for block in data.chunks_mut(BLOCK) {
            let n = block.len();
            let len = n.next_multiple_of(8);
            if n == len {
                self.process_tile(block, n);
            } else {
                let mut padded = [0.; BLOCK];
                padded[..n].copy_from_slice(block);
                self.process_tile(&mut padded[..len], n);
                block.copy_from_slice(&padded[..n]);
            }
        }
    }

    #[inline]
    #[target_feature(enable = "neon")]
    fn process_tile(&mut self, data: &mut [f32], n: usize) {
        let len = data.len();
        match &mut self.input {
            Input::Mono(weights) => self.stack.start(data, weights),
            Input::Wide(w) => w.run(data, n, &mut self.stack),
        }
        self.stack.run::<8>(data, n, true);
        // A single-tap output has no past samples. Read the stack
        // directly and write to the caller's buffer on complete tiles.
        let window = if self.history.past == 0 {
            &self.stack.head[..len]
        } else {
            self.history
                .current(len)
                .copy_from_slice(&self.stack.head[..len]);
            self.history.window()
        };
        // Reduce to mono in batches of four times. Transpose the final
        // rows so all eight channels accumulate in the original order.
        for pos in (0..len).step_by(4) {
            let mut sum = splat(self.bias);
            for (k, weights) in self.head.iter().enumerate() {
                let rows = &window[pos + k..pos + k + 4];
                for (g, &w) in weights.iter().enumerate() {
                    let a = vzip1q_f32(rows[0][g], rows[2][g]);
                    let b = vzip1q_f32(rows[1][g], rows[3][g]);
                    let c = vzip2q_f32(rows[0][g], rows[2][g]);
                    let d = vzip2q_f32(rows[1][g], rows[3][g]);
                    sum = vfmaq_laneq_f32::<0>(sum, vzip1q_f32(a, b), w);
                    sum = vfmaq_laneq_f32::<1>(sum, vzip2q_f32(a, b), w);
                    sum = vfmaq_laneq_f32::<2>(sum, vzip1q_f32(c, d), w);
                    sum = vfmaq_laneq_f32::<3>(sum, vzip2q_f32(c, d), w);
                }
            }
            // SAFETY: four f32 lanes in consecutive memory, as in pack().
            let out: [f32; 4] = unsafe { std::mem::transmute(vmulq_n_f32(sum, self.scale)) };
            data[pos..pos + 4].copy_from_slice(&out);
        }
        if self.history.past != 0 {
            self.history.advance(n);
        }
    }
}
