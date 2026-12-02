# Legacy escape fixtures

Small pre-2007 DWG files whose TEXT value holds a `\U+XXXX` (CIF) or
`\M+nXXXX` (MIF) escape as it is, for reader tests. The DWG writer made such
files from a literal escape in the text until #868. Since then it writes that
backslash as `\U+005C`, so the text reads back unchanged and the file holds no
escape.

| File | Version | `$DWGCODEPAGE` | TEXT in the file | Also in `$DIMPOST` | Read as | Used by |
|---|---|---|---|---|---|---|
| `ac1015_held_0.dwg` | AC1015 | ANSI_1252 | `94\U+00B0` | yes | `94°` | `legacy_cif_escape_content.rs` |
| `ac1015_held_1.dwg` | AC1015 | ANSI_1252 | `94\U+00b0` | yes | `94°` | `legacy_cif_escape_content.rs` |
| `ac1015_held_2.dwg` | AC1015 | ANSI_1250 | `A\U+0104B` | yes | `AĄB` | `legacy_cif_escape_content.rs` |
| `ac1018_held_0.dwg` | AC1018 | ANSI_1252 | `94\U+00B0` | yes | `94°` | `legacy_cif_escape_content.rs` |
| `ac1018_held_1.dwg` | AC1018 | ANSI_1252 | `94\U+00b0` | yes | `94°` | `legacy_cif_escape_content.rs` |
| `ac1018_held_2.dwg` | AC1018 | ANSI_1250 | `A\U+0104B` | yes | `AĄB` | `legacy_cif_escape_content.rs` |
| `ac1015_not_held.dwg` | AC1015 | ANSI_1252 | `\U+2205 x` | yes | `∅ x` | `legacy_cif_escape_content.rs` |
| `ac1015_ansi_936_cif.dwg` | AC1015 | ANSI_936 | `\U+0E01\U+0E02` | no | `กข` | `issue55.rs` |
| `ac1015_ansi_936_mif.dwg` | AC1015 | ANSI_936 | `\M+5BCFE\M+5BAC5` | no | `件号` | `issue55.rs` |
| `ac1009_escapes.dwg` | AC1009 | ANSI_1252 | `\U+4E2D\U+6587 \U+4EF6\U+53F7` | no | `中文 件号` | `r12_dwg_roundtrip.rs` |

The R12 file holds CIF escapes only: the R12 writer passes the text through a
DXF that it reads back, and before #868 that read decoded any `\M+` escape, so
the writer could not put one in an R12 file.

They were written by this crate's `DwgWriter`, with the library code of commit
`67b57e1d` (`main` before #868; the #868 red-tests commit changes only tests),
from drawings made in code: one TEXT entity and the default tables, no other
content. The generator is `tests/legacy_escape_fixtures.rs`, which runs only
when `ACADRUST_WRITE_LEGACY_ESCAPE_FIXTURES` is set:

```
ACADRUST_WRITE_LEGACY_ESCAPE_FIXTURES=1 cargo test --test legacy_escape_fixtures
```

Run on the red-tests commit, it writes the same bytes again. On a commit with
the fix it fails before writing anything, because each file it would write no
longer holds the escape: it reads every file back and checks that first.
