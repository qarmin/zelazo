# Embedded fonts

Tests and the reference renderer use only these fonts, never system fonts, so that text looks the same on every machine.

| File | Family | License | Source |
| --- | --- | --- | --- |
| `NotoSans-Regular.ttf`, `NotoSans-SemiBold.ttf` | Noto Sans 400 and 600 | SIL OFL 1.1 (`OFL-NotoSans.txt`) | https://github.com/notofonts/notofonts.github.io (unhinted) |
| `JetBrainsMono-Regular.ttf` | JetBrains Mono 400 | SIL OFL 1.1 (`OFL-JetBrainsMono.txt`) | https://github.com/JetBrains/JetBrainsMono |

The files are subsets made with fonttools `pyftsubset` (hinting removed, layout features `kern liga calt ccmp locl mark mkmk mset` kept) containing Basic Latin, Latin-1, Latin Extended-A/B (Polish and the other Latin languages), combining marks, general punctuation, currency, letterlike symbols, arrows, math operators, box drawing and shapes. Neither upstream license reserves a font name, so subsetting and redistributing under the same license is allowed.

Regenerate:

```sh
pyftsubset Font.ttf --unicodes="U+0020-007E,U+00A0-024F,U+0300-036F,U+2000-206F,U+20A0-20CF,U+2100-214F,U+2190-21FF,U+2200-22FF,U+2300-23FF,U+2500-257F,U+25A0-25FF,U+2600-26FF,U+2713-2714,U+2022,U+FFFD" \
  --layout-features='kern,liga,calt,ccmp,locl,mark,mkmk,mset' --no-hinting --notdef-outline --output-file=out.ttf
```
