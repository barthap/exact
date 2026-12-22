# One click in a split tab

Both Linux runs open the same two-tab layout at 720 × 140. Add has the same scene bounds in both runs. On the parent, the right pane is blank and the click leaves Total at 0. On the draft, that click hits Add and Total reaches 1. The PNGs are lossless conversions of the host's frame buffer.

To repeat the test, copy this folder beside a checkout named `exact`. Check out the parent from `commits` there and run the first command in this folder. Switch that checkout to the draft commit and run the second.

```sh
cargo run --locked --bin compare -- split.contract before /library 'Total 0'
cargo run --locked --bin compare -- split.contract after /library 'Total 1'
```
