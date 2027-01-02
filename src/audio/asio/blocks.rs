use maolan_asio::CallbackContext;

trait Planar {
    fn input(&self, ch: usize) -> &[f32];
    fn output(&mut self, ch: usize) -> &mut [f32];
}

impl Planar for CallbackContext<'_> {
    fn input(&self, ch: usize) -> &[f32] {
        self.input(ch)
    }
    fn output(&mut self, ch: usize) -> &mut [f32] {
        self.output(ch)
    }
}

// ASIO uses one buffer per channel. The engine consumes interleaved blocks.
// Preallocate one block per direction, even for devices with large periods.
pub(super) struct Blocks {
    input: Vec<f32>,
    output: Vec<f32>,
    filled: usize,
    size: usize,
}

impl Blocks {
    pub(super) fn new(size: usize, ins: usize, outs: usize) -> Self {
        Self {
            input: vec![0.; size * ins],
            output: vec![0.; size * outs],
            filled: 0,
            size,
        }
    }

    pub(super) fn transfer(
        &mut self,
        ctx: CallbackContext<'_>,
        process: impl FnMut(&[f32], &mut [f32]),
    ) {
        self.render(ctx.frames(), ctx, process);
    }

    fn render(
        &mut self,
        frames: usize,
        mut ctx: impl Planar,
        mut process: impl FnMut(&[f32], &mut [f32]),
    ) {
        let ins = self.input.len() / self.size;
        let outs = self.output.len() / self.size;
        let immediate = ins == 0 || (self.filled == 0 && frames.is_multiple_of(self.size));
        let mut offset = 0;
        while offset < frames {
            let n = (frames - offset).min(self.size - self.filled);
            let start = self.filled;
            self.filled += n;
            for ch in 0..ins {
                let src = &ctx.input(ch)[offset..offset + n];
                for (frame, x) in self.input[start * ins..].chunks_exact_mut(ins).zip(src) {
                    frame[ch] = *x;
                }
            }
            // Aligned duplex periods can play immediately. Otherwise drain
            // the previous block while gathering the next one across switches.
            if immediate {
                process(&self.input, &mut self.output[..n * outs]);
            }
            for ch in 0..outs {
                let dst = &mut ctx.output(ch)[offset..offset + n];
                for (x, frame) in dst
                    .iter_mut()
                    .zip(self.output[start * outs..].chunks_exact(outs))
                {
                    *x = frame[ch];
                }
            }
            if self.filled == self.size || ins == 0 {
                if !immediate {
                    process(&self.input, &mut self.output);
                }
                self.filled = 0;
            }
            offset += n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Packet<'a> {
        inputs: &'a [Vec<f32>],
        outputs: &'a mut [Vec<f32>],
    }

    impl Planar for Packet<'_> {
        fn input(&self, ch: usize) -> &[f32] {
            &self.inputs[ch]
        }
        fn output(&mut self, ch: usize) -> &mut [f32] {
            &mut self.outputs[ch]
        }
    }

    #[test]
    fn duplex_preserves_channels_and_frame_order_across_driver_periods() {
        for n in [48usize, 64, 96, 128, 192, 256, 441, 1024] {
            let mut blocks = Blocks::new(128, 3, 2);
            let delay = if n.is_multiple_of(128) { 0 } else { 128 };
            let mut outputs = vec![vec![f32::NAN; n]; 2];
            for offset in (0..n * 20).step_by(n) {
                let signal: Vec<_> = (1 + offset..=n + offset).map(|i| i as f32).collect();
                let inputs = [vec![0.; n], signal, vec![-1.; n]];
                let packet = Packet {
                    inputs: &inputs,
                    outputs: &mut outputs,
                };
                blocks.render(n, packet, |src, dst| {
                    assert_eq!(src.len(), 128 * 3);
                    assert_eq!(dst.len(), 128 * 2);
                    for (i, o) in src
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<2>().0)
                    {
                        o.copy_from_slice(&i[1..]);
                    }
                });
                for j in 0..n {
                    assert_eq!(outputs[0][j], (1 + offset + j).saturating_sub(delay) as f32);
                    assert_eq!(outputs[1][j], if offset + j < delay { 0. } else { -1. });
                }
            }
        }
    }

    #[test]
    fn preview_and_capture_open_only_the_requested_direction() {
        let mut preview = Blocks::new(128, 0, 2);
        let mut outputs = vec![vec![f32::NAN; 193]; 2];
        preview.render(
            193,
            Packet {
                inputs: &[],
                outputs: &mut outputs,
            },
            |src, dst| {
                assert!(src.is_empty());
                dst.fill(0.25);
            },
        );
        assert!(outputs.iter().flatten().all(|&v| v == 0.25));
        let mut capture = Blocks::new(128, 2, 0);
        let mut samples = 0;
        for _ in 0..128 {
            capture.render(
                193,
                Packet {
                    inputs: &outputs,
                    outputs: &mut [],
                },
                |src, dst| {
                    assert!(dst.is_empty());
                    assert!(src.iter().all(|&v| v == 0.25));
                    samples += src.len();
                },
            );
        }
        assert_eq!(samples, 128 * 193 * 2);
    }
}
