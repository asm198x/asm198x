//! Intel HEX, laid out as *Hexadecimal Object File Format Specification*,
//! Revision A (Intel, 1988) describes it.
//!
//! A record is a colon, then in hexadecimal digits the number of data bytes,
//! a 16-bit load offset, the record's type, the data and a checksum, which
//! makes the bytes of the record add up to 0 in 8 bits.

/// The most data bytes put in a record. The format allows 255; SjASMPlus
/// writes 16.
const LINE: usize = 16;

/// A file being written.
#[derive(Debug, Default)]
pub(crate) struct IntelHex {
    text: String,
    /// The data for the next record, and where its first byte goes.
    waiting: Vec<u8>,
    at: i64,
    /// The address after the last byte written.
    next: i64,
}

impl IntelHex {
    /// Adds `bytes`, the first of them for `address`. A record's offset is
    /// the low 16 bits of its address.
    pub(crate) fn write(&mut self, address: i64, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if self.at + self.waiting.len() as i64 != address {
            self.flush();
        }
        self.next = address + bytes.len() as i64;
        for (address, byte) in (address..).zip(bytes) {
            if self.waiting.is_empty() {
                self.at = address;
            }
            self.waiting.push(*byte);
            if self.waiting.len() == LINE {
                self.flush();
            }
        }
    }

    /// Adds the `bytes` of a line that runs past the end of a slot of `size`
    /// bytes, where the address after the last is the first again. SjASMPlus
    /// 1.24.0 goes back one byte late, so the first byte past the end has the
    /// address after it.
    pub(crate) fn write_wrapped(&mut self, address: i64, bytes: &[u8], size: i64) {
        let slot = address - address.rem_euclid(size);
        for (address, byte) in (address..).zip(bytes) {
            let mut address = slot + (address - slot) % size;
            if address == slot && self.next == slot + size {
                address += size;
            }
            self.write(address, &[*byte]);
        }
    }

    /// The finished file. `start` is where the program starts running, in a
    /// Start Segment Address record with a segment of 0.
    pub(crate) fn finish(mut self, start: Option<u16>) -> Vec<u8> {
        self.flush();
        if let Some(start) = start {
            let [high, low] = start.to_be_bytes();
            self.record(0, 3, &[0, 0, high, low]);
        }
        self.record(0, 1, &[]);
        self.text.into_bytes()
    }

    fn flush(&mut self) {
        let data = std::mem::take(&mut self.waiting);
        if !data.is_empty() {
            self.record(self.at as u16, 0, &data);
        }
    }

    fn record(&mut self, offset: u16, kind: u8, data: &[u8]) {
        let [high, low] = offset.to_be_bytes();
        // At most `LINE` bytes.
        let mut record = vec![data.len() as u8, high, low, kind];
        record.extend_from_slice(data);
        let sum = record.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        record.push(sum.wrapping_neg());
        self.text.push(':');
        for byte in record {
            self.text.push_str(&format!("{byte:02X}"));
        }
        self.text.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_holds_sixteen_bytes_and_starts_again_at_a_gap() {
        let mut file = IntelHex::default();
        file.write(0x1234, b"HEX only");
        file.write(0x123C, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        file.write(0x3456, &[1]);
        assert_eq!(
            String::from_utf8(file.finish(Some(0))).expect("text"),
            ":10123400484558206F6E6C790102030405060708BF\n\
             :02124400090A95\n\
             :013456000174\n\
             :0400000300000000F9\n\
             :00000001FF\n"
        );
    }

    #[test]
    fn a_file_with_no_start_ends_with_the_end_record_alone() {
        assert_eq!(IntelHex::default().finish(None), b":00000001FF\n");
    }
}
