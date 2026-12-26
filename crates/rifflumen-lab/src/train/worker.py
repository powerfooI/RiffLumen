"""Isolated, local trainer. Uses the official NAM WaveNet and exporter.
Only the training pair crosses stdin. Checkpoint selection never sees the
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


def main():
    if version("neural-amp-modeler") != "0.13.0":
        raise RuntimeError("Expected neural-amp-modeler==0.13.0")
    epochs, rate = map(int, sys.argv[1:3])
    torch.set_num_threads(2)
    torch.manual_seed(45)
    samples = np.frombuffer(sys.stdin.buffer.read(), dtype="<f4").reshape(-1, 2)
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
            input_size=1, condition_size=1, channels=4,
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
        best_epoch=best_epoch, validation_esr=best, context_frames=context,
    ), indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
