use std::ops::Range;

use super::{
    osc::{OscColorResponse, parse_osc_rgb},
    probe::{ColorProbe, ProbeResult},
};

impl ColorProbe {
    pub(super) fn extract_responses(&mut self) {
        let mut ranges = Vec::new();
        let mut i = 0;
        while i + 1 < self.buffer.len() {
            if let Some((end, content)) = self.find_osc_sequence(i) {
                if let Some(response) = OscColorResponse::parse(content, parse_osc_rgb) {
                    self.colors.apply(response);
                    ranges.push(i..end);
                }
                i = end;
            } else {
                break;
            }
        }
        self.remove_ranges(&ranges);
    }

    fn find_osc_sequence(&self, mut i: usize) -> Option<(usize, &[u8])> {
        while i + 1 < self.buffer.len() {
            if self.buffer[i] == 0x1b && self.buffer[i + 1] == b']' {
                let mut j = i + 2;
                while j < self.buffer.len() {
                    if self.buffer[j] == 0x07 {
                        return Some((j + 1, &self.buffer[i + 2..j]));
                    }
                    if self.buffer[j] == 0x1b && self.buffer.get(j + 1) == Some(&b'\\') {
                        return Some((j + 2, &self.buffer[i + 2..j]));
                    }
                    j += 1;
                }
                return None;
            }
            i += 1;
        }
        None
    }

    fn remove_ranges(&mut self, ranges: &[Range<usize>]) {
        if ranges.is_empty() {
            return;
        }
        let mut remaining = Vec::with_capacity(self.buffer.len());
        let mut next = 0;
        for range in ranges {
            if next < range.start {
                remaining.extend_from_slice(&self.buffer[next..range.start]);
            }
            next = range.end;
        }
        if next < self.buffer.len() {
            remaining.extend_from_slice(&self.buffer[next..]);
        }
        self.buffer = remaining;
    }

    pub(super) fn strip_incomplete_osc(&mut self) {
        let mut i = 0;
        while i + 1 < self.buffer.len() {
            if self.buffer[i] == 0x1b && self.buffer[i + 1] == b']' {
                if !self.is_osc_complete(i + 2) {
                    self.buffer.truncate(i);
                    return;
                }
                i = self.skip_osc(i + 2);
            } else {
                i += 1;
            }
        }
    }

    fn is_osc_complete(&self, from: usize) -> bool {
        let mut j = from;
        while j < self.buffer.len() {
            if self.buffer[j] == 0x07 {
                return true;
            }
            if self.buffer[j] == 0x1b && self.buffer.get(j + 1) == Some(&b'\\') {
                return true;
            }
            j += 1;
        }
        false
    }

    fn skip_osc(&self, from: usize) -> usize {
        let mut j = from;
        while j < self.buffer.len() {
            if self.buffer[j] == 0x07 {
                return j + 1;
            }
            if self.buffer[j] == 0x1b && self.buffer.get(j + 1) == Some(&b'\\') {
                return j + 2;
            }
            j += 1;
        }
        j
    }

    pub(super) fn finish(self) -> ProbeResult {
        super::probe::ProbeResult {
            defaults: self.colors.into_defaults(),
            buffered_input: self.buffer,
        }
    }
}
