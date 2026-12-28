//! attos-observability: metrics foundation.
//!
//! Counters, gauges, and a fixed-capacity histogram with nearest-rank
//! percentiles, plus simple jitter statistics. Everything is bounded and
//! deterministic; overflow is reported, never wrapped.

/// Monotonic counter: only adds, never decreases.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counter(pub u64);

impl Counter {
    pub fn inc(&mut self) {
        self.0 = self.0.saturating_add(1);
    }
    pub fn add(&mut self, n: u64) {
        self.0 = self.0.saturating_add(n);
    }
}

/// Signed gauge: settable up or down.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Gauge(i64);

impl Gauge {
    pub fn set(&mut self, v: i64) {
        self.0 = v;
    }
    pub fn inc(&mut self) {
        self.0 = self.0.saturating_add(1);
    }
    pub fn dec(&mut self) {
        self.0 = self.0.saturating_sub(1);
    }
    pub fn get(&self) -> i64 {
        self.0
    }
}

/// Fixed-capacity histogram of non-negative observations.
#[derive(Debug, Clone)]
pub struct Histogram<const N: usize> {
    samples: [u64; N],
    len: usize,
}

impl<const N: usize> Default for Histogram<N> {
    fn default() -> Self {
        Self { samples: [0; N], len: 0 }
    }
}

impl<const N: usize> Histogram<N> {
    /// Record an observation. Rejects when full (reject-not-wrap).
    pub fn record(&mut self, v: u64) -> Result<(), HistError> {
        if self.len == N {
            return Err(HistError::Full);
        }
        self.samples[self.len] = v;
        self.len += 1;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Nearest-rank percentile over recorded samples: index
    /// `ceil(p/100 * n) - 1` of the sorted samples. Errors on empty.
    pub fn percentile(&self, p: u32) -> Result<u64, HistError> {
        if self.len == 0 {
            return Err(HistError::Empty);
        }
        if p == 0 || p > 100 {
            return Err(HistError::BadPercentile(p));
        }
        let mut sorted = self.samples[..self.len].to_vec();
        sorted.sort_unstable();
        let rank = ((p as usize) * self.len).div_ceil(100);
        Ok(sorted[rank - 1])
    }

    /// Jitter stats: (max - min) and mean absolute deviation from the mean.
    pub fn jitter(&self) -> Result<Jitter, HistError> {
        if self.len == 0 {
            return Err(HistError::Empty);
        }
        let s = &self.samples[..self.len];
        let max = *s.iter().max().unwrap();
        let min = *s.iter().min().unwrap();
        let mean = s.iter().sum::<u64>() / self.len as u64;
        let dev: u64 = s.iter().map(|v| {
            if *v >= mean { *v - mean } else { mean - *v }
        }).sum::<u64>() / self.len as u64;
        Ok(Jitter { spread: max - min, mean_deviation: dev })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jitter {
    pub spread: u64,
    pub mean_deviation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistError {
    Full,
    Empty,
    BadPercentile(u32),
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_monotonic_and_gauge_settable() {
        let mut c = Counter(5);
        c.inc();
        c.add(4);
        assert_eq!(c, Counter(10));
        // Saturation, not wrap.
        let mut big = Counter(u64::MAX);
        big.add(1);
        assert_eq!(big, Counter(u64::MAX));

        let mut g = Gauge::default();
        g.set(-3);
        g.dec();
        assert_eq!(g.get(), -4);
        g.set(i64::MIN);
        g.dec();
        assert_eq!(g.get(), i64::MIN); // saturates
    }

    #[test]
    fn histogram_rejects_overflow() {
        let mut h: Histogram<2> = Histogram::default();
        assert_eq!(h.record(1), Ok(()));
        assert_eq!(h.record(2), Ok(()));
        assert_eq!(h.record(3), Err(HistError::Full));
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn percentile_golden_and_monotonic() {
        let mut h: Histogram<10> = Histogram::default();
        for v in [10u64, 20, 30, 40, 50, 60, 70, 80, 90, 100] {
            h.record(v).unwrap();
        }
        // Nearest-rank on n=10: p50 -> rank 5 -> 50; p90 -> rank 9 -> 90;
        // p99 -> rank 10 -> 100.
        assert_eq!(h.percentile(50).unwrap(), 50);
        assert_eq!(h.percentile(90).unwrap(), 90);
        assert_eq!(h.percentile(99).unwrap(), 100);
        // Monotonic in p.
        let p50 = h.percentile(50).unwrap();
        let p90 = h.percentile(90).unwrap();
        let p99 = h.percentile(99).unwrap();
        assert!(p50 <= p90 && p90 <= p99);
        // Bad percentiles fail closed.
        assert_eq!(h.percentile(0), Err(HistError::BadPercentile(0)));
        assert_eq!(h.percentile(101), Err(HistError::BadPercentile(101)));
    }

    #[test]
    fn percentile_empty_errors() {
        let h: Histogram<4> = Histogram::default();
        assert!(h.is_empty());
        assert_eq!(h.percentile(50), Err(HistError::Empty));
        assert_eq!(h.jitter(), Err(HistError::Empty));
    }

    #[test]
    fn jitter_math() {
        let mut h: Histogram<4> = Histogram::default();
        for v in [10u64, 20, 30, 40] {
            h.record(v).unwrap();
        }
        let j = h.jitter().unwrap();
        assert_eq!(j.spread, 30); // max - min
        // mean 25; deviations 15,5,5,15 -> sum 40 / 4 = 10.
        assert_eq!(j.mean_deviation, 10);
        // Constant series has zero jitter.
        let mut c: Histogram<3> = Histogram::default();
        c.record(7).unwrap();
        c.record(7).unwrap();
        c.record(7).unwrap();
        let jc = c.jitter().unwrap();
        assert_eq!(jc.spread, 0);
        assert_eq!(jc.mean_deviation, 0);
    }
}
