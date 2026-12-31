"""Render a local GPUI review PNG on macOS. Run after building the desktop app."""
import argparse
import json
import math
import os
from pathlib import Path
import platform
import shutil
import struct
import subprocess

DESKTOP = Path(__file__).resolve().parent
TARGET = DESKTOP / "target"


def options(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("png", type=Path)
    parser.add_argument("--page", choices=["packs", "pack-install", "format", "live", "versions", "resume", "board", "edited", "mixer", "passages", "setup", "settings", "practice", "tuner", "recovery", "match", "usb", "listen", "blind"],
                        default="setup")
    parser.add_argument("--lang", choices=["zh", "en"], default="en")
    parser.add_argument("--compact", action="store_true")
    parser.add_argument("--preset", type=Path, help="local preset for --page board")
    parser.add_argument("--pack", type=Path, help="local preset ZIP for pack pages")
    parser.add_argument("--track", type=Path)
    parser.add_argument("--reference", type=Path, help="target WAV for --page match")
    parser.add_argument("--cue", type=float, help="position in seconds in --track")
    args = parser.parse_args(argv)
    if args.png.suffix.lower() != ".png" or args.png.exists():
        parser.error("choose a new .png file")
    if args.page in ("packs", "pack-install"):
        if not args.pack or not args.pack.is_file():
            parser.error("choose an existing ZIP with --pack")
    elif args.pack:
        parser.error("use --pack only with a pack page")
    if args.preset and (args.page != "board" or not args.preset.is_file()):
        parser.error("choose an existing preset for --page board")
    if args.page in ("match", "listen", "blind"):
        if (not args.track or not args.track.is_file() or not args.reference
                or not args.reference.is_file() or args.cue is not None):
            parser.error("tone review needs --track DI.wav and --reference target.wav without --cue")
    elif args.reference or (args.track and (args.page != "practice" or not args.track.is_file())):
        parser.error("choose a practice track or a matching pair")
    if args.cue is not None and (not args.track or not math.isfinite(args.cue) or args.cue < 0):
        parser.error("--cue needs --track and a non-negative finite time")
    return args


def replace(source, start, end, text):
    if source.count(start) != 1:
        raise ValueError(f"Unsupported capture source near {start}")
    i = source.index(start)
    j = source.index(end, i) if end else i + len(start)
    return source[:i] + text + source[j:]


def instrument(gpui):
    # GPUI 0.2.2 has no public macOS offscreen readback. Change only a copy of
    # the locked crate and fail closed on drift. Never touch the Cargo registry.
    window = gpui / "src/window.rs"
    code = replace(window.read_text(), "    fn present(&self) {", None,
                   "    /// Present this review frame.\n    pub fn present(&self) {")
    # Metal readback excludes AppKit's window buttons. Use the fullscreen
    # layout at the requested capture size so neither header reserves their space.
    window.write_text(replace(code, "self.platform_window.is_fullscreen()", None, "true"))
    metal = gpui / "src/platform/mac/metal_renderer.rs"
    code = replace(metal.read_text(), "let drawable = if let Some(drawable) = layer.next_drawable()",
                   "loop {", """
        let (w, h) = (i32::from(viewport_size.width) as u64, i32::from(viewport_size.height) as u64);
        if w == 0 || h == 0 { return; }
        let target = metal::TextureDescriptor::new();
        target.set_width(w);
        target.set_height(h);
        target.set_pixel_format(metal::MTLPixelFormat::BGRA8Unorm);
        target.set_storage_mode(metal::MTLStorageMode::Shared);
        target.set_usage(metal::MTLTextureUsage::RenderTarget);
        let texture = self.device.new_texture(&target);
        let drawable = &*texture;
        """)
    code = replace(code, "if self.presents_with_transaction {", "return;", """
                    command_buffer.commit();
                    command_buffer.wait_until_completed();
                    let mut bytes = vec![0u8; (w*h*4) as usize];
                    drawable.get_bytes(bytes.as_mut_ptr() as *mut _, w*4,
                                       metal::MTLRegion::new_2d(0,0,w,h), 0);
                    for px in bytes.chunks_exact_mut(4) { px.swap(0, 2); }
                    if let Some(path) = std::env::var_os("RL_PNG") {
                        if let Err(e) = image::save_buffer(path, &bytes, w as u32, h as u32,
                                                          image::ColorType::Rgba8) {
                            eprintln!("PNG: {e}");
                            std::process::exit(1);
                        }
                    }
                    """)
    metal.write_text(code.replace("metal::MetalDrawableRef", "metal::TextureRef")
                     .replace("Some(drawable.texture())", "Some(drawable)"))


def build(work, compact):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--offline", "--locked", "--format-version=1",
        "--filter-platform", f"{'aarch64' if platform.machine() == 'arm64' else 'x86_64'}-apple-darwin"
    ], cwd=DESKTOP))
    [source] = [Path(p["manifest_path"]).parent for p in metadata["packages"]
                if p["name"] == "gpui" and p["version"] == "0.2.2"]
    instrument(shutil.copytree(source, work / "gpui"))
    app = work / "app"
    for directory in ("src", "crates"):
        shutil.copytree(DESKTOP / directory, app / directory)
    shutil.copy(DESKTOP / "Cargo.lock", app)
    manifest = (DESKTOP / "Cargo.toml").read_text()
    manifest = replace(manifest, '"rifflumen-desktop"', None, '"rifflumen-capture"')
    manifest = replace(manifest, 'path = ".."', None, f'path = {json.dumps(str(DESKTOP.parent))}')
    (app / "Cargo.toml").write_text(manifest + '\n[patch.crates-io]\ngpui = { path = "../gpui" }\n')
    shutil.copy(DESKTOP / "capture/run.rs", app / "src/profile.rs")
    main = app / "src/main.rs"
    code = replace(main.read_text(), '.expect("Open RiffLumen window")', None,
                   '.unwrap_or_else(|e| { eprintln!("Window: {e}"); std::process::exit(1) })')
    if compact:
        code = replace(code, 'size(px(1240.), px(798.))', None, 'size(px(1000.), px(680.))')
    main.write_text(code)
    subprocess.run(["cargo", "build", "--offline", "--manifest-path", app / "Cargo.toml",
                    "--target-dir", TARGET, "--features", "profiling"], cwd=DESKTOP, check=True)
    return TARGET / "debug/rifflumen-capture"


def main():
    args = options()
    TARGET.mkdir(exist_ok=True)
    # A stable source path reuses the incremental GPUI cache across captures.
    # mkdir is exclusive so simultaneous captures cannot share a binary.
    work = TARGET / "review-capture"
    work.mkdir()
    try:
        binary = build(work, args.compact)
        png = work / "frame.png"
        env = {k: v for k, v in os.environ.items() if not k.startswith("RL_")}
        env.update(RL_HOME=str(work / "library"), RL_PAGE=args.page, RL_LANG=args.lang,
                   RL_PNG=str(png))
        if args.pack:
            env["RL_PACK"] = str(args.pack.resolve())
        if args.preset:
            env["RL_PRESET"] = str(args.preset.resolve())
        if args.track:
            env["RL_TRACK"] = str(args.track.resolve())
        if args.reference:
            env["RL_REFERENCE"] = str(args.reference.resolve())
        if args.cue is not None:
            env["RL_CUE"] = str(args.cue)
        subprocess.run([binary, "--profile"], env=env, check=True, timeout=20)
        data = png.read_bytes()
        if not data.startswith(b"\x89PNG\r\n\x1a\n") or min(struct.unpack(">II", data[16:24])) < 1:
            raise ValueError("No usable GPUI frame")
        with args.png.open("xb") as output:
            output.write(data)
    finally:
        shutil.rmtree(work)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        raise SystemExit(f"Capture failed: {exc}") from exc
