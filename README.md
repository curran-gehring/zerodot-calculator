# ZeroDot Calculator

A Windows calculator that is already open when you want it. It starts hidden at sign-in and
stays loaded, so holding **0** and pressing **.** on the numpad shows it in one frame instead
of waiting on a cold start.

## Install

Download `ZeroDotCalculator-<version>.msi` from
[Releases](https://github.com/curran-gehring/zerodot-calculator/releases) and run it. It
installs for your account only (no administrator prompt), adds a Start menu shortcut and a
sign-in entry, and opens the calculator. Uninstall it from Settings → Apps.

Windows 10 or 11, 64-bit.

## What it does

- **The hotkey.** Hold numpad 0 and press numpad . (Ins and Del with NumLock off, or the
  Insert and Delete keys) to bring it up; the same again puts it away. A 0 tapped on its own
  still types, when you let go of it. With Ctrl, Alt, Shift or Win held the keys do what they
  always do (Shift+Insert pastes). It doesn't work while a program running as administrator is
  in front.
- **Keypad = your numpad.** ÷ × − across the top, tall + and =, wide 0.
- **Paper tape.** A plain run of + and − prints like an adding machine (each entry, then the
  bold total with an item count); anything else prints the expression and its total. Negative
  totals print red. Click a line to reuse its number. Ctrl+Shift+Del clears the tape.
- **Typed math.** `sqrt(2)`, `sq(2)` or `√2`, `pi` or `π`, `e`, `^`, `( )`, `sin cos tan`,
  `asin acos atan`, `ln`, `log`. `2π` and `3(4+1)` multiply. A missing `)` is supplied on Enter.
- **Normal precedence.** 2 + 3 × 4 = 14; 2^3^2 = 512. Percent follows desk-calculator rules:
  200 + 10% = 220, 200 × 10% = 20.
- **Precise.** Arithmetic runs at 320 bits (about 96 digits) and is shown to at most 32
  significant digits, so 0.1 + 0.2 = 0.3 and 0.3 − 0.1 − 0.2 = 0. In degrees, whole multiples
  of 90° are exact (cos 90 = 0, tan 90 is an error).
- **Live answer.** The result previews in grey while you type and turns solid on Enter.
- **Written like math.** Powers are raised as you type (the caret rises with them), a square
  root is one drawn stroke whose bar covers its argument, `asin` reads sin⁻¹, numbers get
  separators and `1.5E3` reads 1.5 × 10³. Brackets appear wherever the display would otherwise
  read differently from what is calculated.
- **Conversions.** `3.4 kg to lb`, `4356 kcal/lb in kcal/kg`, `340 ppm to lb/ton`,
  `100 bu corn to ton`, `70 f to c`, `(40 × 50) lb to kg`. Units divide (`g/head/day`), and a
  ton is 2,000 lb (`t`/`tonne` is metric). Weight, feed rates (ppm, %, g/ton, lb/ton),
  energy (kcal, Mcal, BTU), vitamin units (IU, KIU), bushels by grain, length, area, volume,
  temperature, pressure, speed, power and time. The answer keeps its unit; Ctrl+C copies the
  number.
- **Date spans.** `dec 3, 2025 to aug 4, 2027` shows 609 days and 1 year, 8 months, 1 day
  (parts that are zero are left off). Dates can be `December 3 2025`, `12/3/2025` (month
  first) or `today`/`tomorrow`/`yesterday`; a date without a year is this year.

## One-handed shortcuts

With ZeroDot in front and NumLock on, hold numpad **0** for about a fifth of a second
(180 ms), then tap a second numpad key. Faster overlaps type normally. The original
**0 + .** show/hide shortcut still works immediately from any application.

| Hold 0 and tap | Action |
|---|---|
| Enter | Copy the answer without separators and hide |
| 9 | Copy, hide and send Ctrl+V to the previous window |
| 7 | Undo the most recent clear, including `..` |
| + | Insert the last tape total at the caret |
| − | Backspace |
| × | Toggle always on top |
| ÷ | Clear entry |

Paste-back uses the current field in the previous window. It checks the window and
clipboard before sending Ctrl+V. If those checks fail, the answer stays copied and a
beep signals that you should paste manually. Some apps do not accept Ctrl+V.

Tape history is saved locally in `%LOCALAPPDATA%\ZeroDot Calculator\tape.json`
(up to 2,000 rows including spacers). Ctrl+Shift+Del removes it. Unfinished calculations
and undo are session-only.

## Keys

| Key | Does |
|---|---|
| Enter or = | equals, then repeat the outer operation (5 × 2 → 10 → 20 → 40) |
| F1 | shortcut guide |
| Ctrl+Z | undo the last clear or clear entry |
| Esc or `..` | clear the calculation (C) and keep the tape. Tap the numpad decimal or period twice in a row. |
| Del | clear entry (CE) |
| Backspace | delete back (a whole name like `sin` at once) |
| F9 | ± on the number at the caret |
| F2 | DEG / RAD |
| ← → Home End | move the caret |
| Ctrl+C / Ctrl+V | copy the answer (full precision, no separators) / paste a number |
| Ctrl+Q | quit (× and Alt+F4 only hide it) |

## Build

```powershell
cargo test
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

Building needs Rust's MSVC toolchain and the Windows SDK (both come with the Visual Studio
C++ build tools); the SDK's resource compiler embeds the icon.

`package.ps1` builds `target\release\zerodot.exe` and the installer,
`dist\ZeroDotCalculator-<version>.msi`, with [WiX 5](https://wixtoolset.org/)
(`dotnet tool install --global wix --version 5.0.2`, then
`wix extension add -g WixToolset.Util.wixext/5.0.2`). The installer is defined in
`installer\zerodot.wxs`. To run a build without installing it, start
`target\release\zerodot.exe`; `--background` starts it hidden.

## Layout

- `src/lexer.rs`, `src/parser.rs`, `src/eval.rs`: typed text → tokens → AST → value.
- `src/format.rs`, `src/pretty.rs`: decimal printing and the after-Enter expression.
- `src/tape.rs`, `src/editor.rs`, `src/mathline.rs`: the tape, the expression line and how
  math is laid out (levels and roots).
- `src/query.rs`, `src/units/`, `src/dates/`: conversions and date spans.
- `src/hotkey.rs`: when the 0 + . chord fires and which keys still type. All of the above is
  platform-neutral and tested in `tests/` and in each module.
- `src/ui/`: the Win32 + Direct2D window, and the keyboard hook (`hotkey.rs`) on its own
  thread. Geometry in `layout.rs` comes from the approved design.
- `assets/icon/`: the app icon, drawn separately at each Windows size (16 to 256 px) and
  packed into `zerodot.ico`.

## License

MIT; see [LICENSE](LICENSE).
