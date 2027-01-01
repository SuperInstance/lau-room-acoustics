# Changelog

## 0.2.0

Fixed
- C50, C80 and D50 used half the energy decay rate, so clarity was understated.
- `all_modes` missed modes along the longer sides of long rooms.
- Impossible rooms (NaN or out-of-range absorption, sizes not positive) gave ordinary-looking results.
- `AcousticDiff::is_similar` was true only for identical mode counts.
- `frequency_spectrum` dropped the top bin.
- `mode_count` in the analysis counts only modes below the Schroeder frequency, as the summary says.
- Very large requests no longer exhaust memory.

Changed
- Mode functions, `full_analysis` and `compare` return `Result`.
- `is_causal` takes the sample index at which the source started; before, it was always true.
- `early_decay_time` equals RT60.
- `first_reflection_distance` and `attenuation` give NaN for impossible input.
- `AcousticDiff` has a new field, `mode_count_max`.
