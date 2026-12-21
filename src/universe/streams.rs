use super::*;
pub(super) struct Streams {
    state: [u64; 6],
    pub draws: [usize; 6],
}
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
impl Streams {
    pub fn new(seed: u64, arm: &str) -> Self {
        let mut state = std::array::from_fn(|i| mix(seed ^ ((i as u64 + 1) << 56)));
        for (i, tag) in [(0, "placement"), (1, "motion"), (3, "order")] {
            if arm == tag || arm == "combined" {
                state[i] = mix(state[i] ^ 1)
            }
        }
        Self {
            state,
            draws: [0; 6],
        }
    }
    pub fn draw(&mut self, i: usize) -> u64 {
        self.draws[i] += 1;
        self.state[i] = self.state[i].wrapping_add(0x9e3779b97f4a7c15);
        mix(self.state[i])
    }
    pub fn vector(&mut self, i: usize) -> V {
        let mut f = || (self.draw(i) >> 11) as f64 / (1u64 << 52) as f64 - 1.;
        V(f(), f(), f())
    }
}
