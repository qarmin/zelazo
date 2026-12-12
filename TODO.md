# TODO

What is still to do after the first working version (0.1). This is the short overview; the detail lives in the linked documents, which stay the source of truth: `docs/ROADMAP.md` (open work, with measurements), `docs/OPEN_QUESTIONS.md` (decisions waiting for the maintainer), `docs/PERFORMANCE_TODO.md` (larger performance pieces), `TO_REPORT.md` (problems in dependencies still to report upstream).

## Before publishing to crates.io

- Decide the final name, check that the crate names `zelazo-*` are free, and add `repository`, `description`, `readme`, `keywords` and `categories` to every `Cargo.toml`.
- Fill in `CHANGELOG.md` (only the 0.1 stub exists); breaking changes are allowed from 0.2 but must be described there.
- Report the entries of `TO_REPORT.md` upstream (nothing is reported yet) and link the issues.
- Review the default features of `zelazo-raster-cpu` (`jpeg`, `tiff`): decision 61 leaves codecs to applications (`docs/OPEN_QUESTIONS.md` 23).
- Run the long checks once on the release commit: `just check`, `just cross`, `just test-aarch64`, `just test-window`, `just test-mutter`, `just doc`.
- `spikes/` keeps only code and `REPORT.md` tables in git; consider moving it to a separate repository later.

## Framework

- Animations sampled on the render thread instead of the window thread.
- A real input method (ibus, fcitx, CJK text); only synthetic IME tests exist.
- macOS and the GL backend on Windows and macOS (only wgpu and the CPU renderer draw there).
- winit 0.31, once `accesskit_winit` supports it.
- Video from GPU memory on Windows (D3D11/D3D12 shared handles).
- `zelazo-test` rebuild time is slightly over the 3 s budget of `just build-times`.
- `two_windows` measures nothing when one window covers the other on Wayland.

## Devices

- i.MX8 (GC7000L) was never run; check wgpu with the Vivante driver.
- Window modes (`fullscreen`, `borderless`, touch) not tried on Weston with a real touch screen (`docs/OPEN_QUESTIONS.md` 17).

## Performance

- Whole-page text changes, building a frame while the previous one is painting, CPU use while scrolling at 60 fps, 4K video, memory on very large pages, scrolled plain lists on i.MX6, allocator pressure on the window thread. Numbers and ideas in `docs/ROADMAP.md` "Performance" and `docs/PERFORMANCE_TODO.md`.

## Look

- The focus ring of a primary button is invisible in the light theme, pressed states of text areas and dropdowns look like rest in the dark and neon themes, an empty disabled text field looks enabled, a `text_input` in a row has no width of its own (`docs/OPEN_QUESTIONS.md` 22, 24, 25).

## Housekeeping

- The `rust-setup` template still lists the lint `from_iter_instead_of_collect`, which clippy removed.
