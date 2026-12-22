# Metrics (attos-observability)

Bounded, deterministic metric primitives for the actor runtime.

## Primitives

- `Counter` — monotonic u64; `add` saturates, never wraps.
- `Gauge` — signed i64; `set`/`inc`/`dec` with saturation at the bounds.
- `Histogram<N>` — fixed-capacity observation buffer (`[u64; N]` with a
  `len` counter). `record` past capacity is `Full` — reject-not-wrap,
  never silent eviction.

## Percentiles

`percentile(p)` uses the **nearest-rank** method over sorted samples:
rank = `ceil(p/100 * n)`, result = `sorted[rank - 1]`. `p` must be in
`1..=100` (`BadPercentile` otherwise); an empty histogram is `Empty`.
Percentiles are monotonic in `p` by construction.

## Jitter

`jitter()` returns `Jitter { spread, mean_deviation }`:

- `spread` = max − min.
- `mean_deviation` = mean absolute deviation from the integer mean
  (floor division), matching the deterministic-integer convention used
  fleet-wide.

## Conventions shared with the fleet

- Fail-closed: empty samples and out-of-range percentiles error.
- Reject-not-wrap: histogram overflow and counter saturation.
- Model checks are not implementation proofs: this validates the metric
  contract, not a full telemetry pipeline.