"""Isolated, local trainer. Uses the official NAM WaveNet and exporter.
Only training signals cross stdin. Checkpoint selection never sees the
external test take. No audio I/O, checkpoints or tracking services.
"""
import copy
import json
import math
import sys
from importlib.metadata import version
from pathlib import Path

import numpy as np
import torch
from nam.models import WaveNet


def refine_amp(net, x, y, ir, epochs):
    """Train the same amp on both its isolated and its driven input range.

    The drive is already rendered by Rust. Backpropagate through the fixed
    cabinet using overlap-save, discarding every circularly wrapped sample.
    The last fifth of each training probe is reserved for model selection.
    """
    split = x.shape[1] * 4 // 5
    history = net.receptive_field - 1
    hop = len(ir)
    window = 2 * hop
    response = torch.fft.rfft(ir, n=window)
    taper = torch.hann_window(512)

    def chunks(a, b):
        inputs = x[:, a:b].unfold(1, window + history, hop)
        refs = y[:, a+history:b].unfold(1, window, hop)
        return inputs, refs[:, :, hop:]

    def spectrum(signal):
        frames = signal.unfold(2, 512, 256) * taper
        mag = torch.fft.rfft(frames).abs()[..., :129]
        return torch.log1p(mag / 0.04)

    def losses(inputs, refs, power):
        pred = net(inputs.flatten(0, 1), pad_start=False).reshape(2, -1, window)
        wet = torch.fft.irfft(torch.fft.rfft(pred[1]) * response, n=window)
        actual = torch.stack((pred[0], wet))[:, :, hop:]
        mse = (actual - refs).square().mean((1, 2)) / power
        # Include transients and short-time spectra in addition to waveform error.
        edge = (actual.diff() - refs.diff()).square().mean((1, 2))
        edge = edge / refs.diff().square().mean((1, 2)).clamp(min=1e-8)
        spectral = (spectrum(actual) - spectrum(refs)).square().mean((1, 2, 3))
        return mse + 0.4 * edge + 0.5 * spectral

    power = y[:, :split].square().mean(1)
    valid, targets = chunks(split, x.shape[1])
    valid_power = targets.square().mean((1, 2))
    if torch.minimum(power, valid_power).min() < 1e-9:
        raise ValueError("Missing amp or serial training signal")
    optimizer = torch.optim.Adam(net.parameters(), lr=0.001)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(optimizer, epochs, eta_min=0.00005)
    best = math.inf
    for epoch in range(epochs + 1):
        if epoch:
            net.train()
            inputs, refs = chunks(torch.randint(hop, (1,)).item(), split)
            for ids in torch.randperm(inputs.shape[1]).split(8):
                optimizer.zero_grad(set_to_none=True)
                loss = losses(inputs[:, ids], refs[:, ids], power).sum()
                if not torch.isfinite(loss):
                    raise ValueError("Unstable serial training")
                loss.backward()
                torch.nn.utils.clip_grad_norm_(net.parameters(), 1.0)
                optimizer.step()
            schedule.step()
        net.eval()
        with torch.no_grad():
            scores = losses(valid, targets, valid_power)
            if scores.sum().item() < best:
                best = scores.sum().item()
                weights = copy.deepcopy(net.state_dict())
                result = dict(best_epoch=epoch, validation_loss=scores.tolist())
        print(f"Serial {epoch}/{epochs} | best joint loss {best:.5f}", flush=True)
    if not math.isfinite(best):
        raise ValueError("No finite amp checkpoint")
    net.load_state_dict(weights)
    return result


def main():
    if version("neural-amp-modeler") != "0.13.0":
        raise RuntimeError("Expected neural-amp-modeler==0.13.0")
    epochs, rate, count, taps = map(int, sys.argv[1:5])
    torch.set_num_threads(2)
    torch.manual_seed(45)
    raw = np.frombuffer(sys.stdin.buffer.read(), dtype="<f4")
    samples = raw[:2*count].reshape(count, 2)
    x, y = (torch.from_numpy(col.copy()) for col in samples.T)
    split = x.numel() * 4 // 5
    scale = 0.25 / x[:split].abs().max().clamp(min=1e-4)
    x = x * scale
    output_scale = y[:split].abs().max().clamp(min=0.005).item()
    y = y / output_scale
    dilations = [1, 2, 4, 8, 16, 32, 64, 128]
    net = WaveNet.init_from_config(dict(
        sample_rate=rate, head_scale=output_scale,
        layers_configs=[dict(
            # The driven amp spans both ranges. Eight channels also fit
            # the single-stack accelerated inference path on Apple Silicon.
            input_size=1, condition_size=1, channels=8 if taps else 4,
            kernel_sizes=[3] * len(dilations), dilations=dilations,
            activation="Tanh", gated=False,
            head=dict(out_channels=1, kernel_size=1, bias=True),
        )],
    ))
    context = net.receptive_field - 1
    window = 2048
    span = window + context
    holdout = y[split + context:]
    if holdout.square().mean() < 1e-6:
        raise ValueError("No usable wet signal in the validation tail")
    optimizer = torch.optim.Adam(net.parameters(), lr=0.004)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(optimizer, epochs, eta_min=0.0005)
    best = math.inf
    best_epoch = 0
    for epoch in range(1, epochs + 1):
        net.train()
        start = torch.randint(window, (1,)).item()
        inputs = x[start:split].unfold(0, span, window)
        targets = y[start+context:split].unfold(0, window, window)
        for ids in torch.randperm(len(inputs)).split(8):
            optimizer.zero_grad(set_to_none=True)
            guess = net(inputs[ids], pad_start=False) / output_scale
            loss = (guess - targets[ids]).square().mean()
            if not torch.isfinite(loss):
                raise ValueError("Unstable training")
            loss.backward()
            torch.nn.utils.clip_grad_norm_(net.parameters(), 1.0)
            optimizer.step()
        schedule.step()
        net.eval()
        with torch.no_grad():
            pred = net(x[split:], pad_start=False) / output_scale
            score = ((pred - holdout).square().mean() / holdout.square().mean()).item()
            if score < best:
                best = score
                weights = copy.deepcopy(net.state_dict())
                best_epoch = epoch
        print(f"Epoch {epoch}/{epochs} | validation ESR {score:.5f}", flush=True)
    if not best_epoch:
        raise ValueError("No finite checkpoint")
    net.load_state_dict(weights)
    joint = None
    if taps:
        ir = torch.from_numpy(raw[2*count:2*count+taps].copy())
        serial = torch.from_numpy(raw[2*count+taps:].copy()).reshape(count, 2)
        joint = refine_amp(
            net, torch.stack((x, serial[:, 0] * scale)),
            torch.stack((y * output_scale, serial[:, 1])), ir, epochs,
        )
        joint["before_refinement_esr"] = best
        with torch.no_grad():
            pred = net(x[split:], pad_start=False) / output_scale
            best = ((pred - holdout).square().mean() / holdout.square().mean()).item()
    with torch.no_grad():
        # Bake the training normalization into every raw-input path.
        # A standalone .nam must use exactly the original DI scale.
        probe = torch.zeros(4096)
        probe[256:3072] = torch.sin(torch.arange(2816) * 0.072) * (0.1 / scale)
        expected = net(probe * scale)
        for name, value in net.named_parameters():
            if name.endswith(("._rechannel.weight", "._input_mixer.weight")):
                value.mul_(scale)
        torch.testing.assert_close(net(probe), expected, atol=2e-5, rtol=1e-4)
        net.export(Path("."))
        check = torch.stack((probe, expected), dim=1).numpy()
        if not np.isfinite(check).all():
            raise ValueError("Invalid exported probe")
        check.astype("<f4").tofile("parity.bin")
    Path("training.json").write_text(json.dumps(dict(
        trainer=version("neural-amp-modeler"), torch=torch.__version__,
        device="cpu", seed=45, sample_rate=rate, training_frames=split,
        validation_frames=len(holdout), epochs=epochs,
        best_epoch=best_epoch, validation_esr=best, context_frames=context, serial=joint,
    ), indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
