# Fonts only tests read

| File | What | License | Source |
| --- | --- | --- | --- |
| `Roboto-GreekExt-Variable.ttf` | The `greek-ext` subset of variable Roboto (one letter, U+1F4D, with a `wght` axis from 100 to 900), the smallest variable font at hand | SIL OFL 1.1 (`OFL-Roboto.txt`, no reserved font name) | https://github.com/googlefonts/roboto-classic through `@fontsource-variable/roboto` (`roboto-greek-ext-wght-normal.woff2` decompressed with fonttools) |
| `NotoColorEmoji-Partial.ttf` | Digits, `#`, `*`, (c) and (r) of Noto Color Emoji as bitmaps (`CBDT`), without outlines | SIL OFL 1.1 (`OFL-NotoColorEmoji.txt`) | https://github.com/googlefonts/noto-emoji through the crate `owned_ttf_parser` 0.20.0 (`fonts/`) |
| `TestGlyphs-Colr1.ttf` | Glyphs of `COLR` version 1: every gradient, transform and composite mode, clip boxes, parts in the color of the text | Apache-2.0 | https://github.com/googlefonts/color-fonts through the crate `ttf-parser` 0.25.1 (`tests/fonts/colr_1.ttf`) |
| `NotoSansCJK-Partial.ttc` | U+76F4, U+4ECA (what fontique asks fontconfig for) and U+3002 of the five families of Noto Sans CJK, without `locl`: each family has the shape of its region only | SIL OFL 1.1 (`OFL-NotoSansCJK.txt`, copyright 2014-2021 Adobe, reserved font name 'Source') | https://github.com/notofonts/noto-cjk (`Sans/OTC/NotoSansCJK-Regular.ttc` cut with `fontTools.subset`) |
| `NotoSansCJKjp-Partial.otf` | The same characters of the Japanese family alone, with the shapes of the other regions behind `locl` | as above | as above |
| `NotoSansDevanagari-Partial.ttf` | Six letters and signs with the substitutions between them, for conjuncts and reordered vowels | SIL OFL 1.1 (`OFL-NotoSansDevanagari.txt`) | https://github.com/notofonts/devanagari (cut with `fontTools.subset`, every feature kept) |
| `NotoSansCJKkr-Partial.otf` | The syllables U+AC00 and U+C740 of the Korean family of Noto Sans CJK, and the three letters the second one is made of | as `NotoSansCJK-Partial.ttc` | as `NotoSansCJK-Partial.ttc` |
| `NotoSansThai-Partial.ttf` | Ten letters, vowels and tones, for marks over and under a letter | SIL OFL 1.1 (`OFL-NotoSansThai.txt`) | https://github.com/notofonts/thai (cut with `fontTools.subset`, every feature kept) |
| `NotoSansLao-Partial.ttf` | Eight letters, vowels and tones, as above | SIL OFL 1.1 (`OFL-NotoSansLao.txt`) | https://github.com/notofonts/lao (cut in the same way) |
