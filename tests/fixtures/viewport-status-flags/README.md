# viewport-status-flags.dwg

AC1032 drawing with three paper-space viewports on `Layout1`, each with a
different VIEWPORT status-flag value (group 90) stored in the DWG record:

| Handle | Group 90  | Meaning                                              |
|--------|-----------|------------------------------------------------------|
| `32`   | `0x4000`  | view locked; neither 0x8000 nor 0x20000 (on)         |
| `33`   | `0xC000`  | view locked + "currently always enabled" (on)        |
| `34`   | `0x24000` | view locked + "turns the viewport off" (off)         |

`0x4000` is the value ezdxf writes for a locked viewport; AutoCAD keeps it
when it saves such a drawing as DWG, and displays and plots the viewport.
The file was written with acadrust `main` @ cc68c441 (whose writer stores the
in-memory flags verbatim) so the record holds exactly these values.
