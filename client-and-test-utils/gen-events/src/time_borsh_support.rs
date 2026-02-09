use chrono::{DateTime, TimeZone, Utc};
use std::io::Error;
use std::io::{Read, Result, Write};
use std::time::Duration;

use borsh::{BorshDeserialize, BorshSerialize};
use tokio::time::Instant;

/// Serializes a Duration to a writer using borsh format.
///
/// # Errors
///
/// Returns an error if writing to the writer fails.
pub fn serialize_borsh_duration<W: Write>(obj: &Duration, writer: &mut W) -> Result<()> {
    BorshSerialize::serialize(&obj.as_nanos(), writer)?;
    Ok(())
}

/// Deserializes a Duration from a reader using borsh format.
///
/// # Errors
///
/// Returns an error if reading from the reader fails.
pub fn deserialize_borsh_duration<R: Read>(reader: &mut R) -> Result<Duration> {
    let nanos = u128::deserialize_reader(reader)?;
    Ok(Duration::from_nanos(nanos as u64))
}

// skip serialization of Instant - Instant doesn't implement Default so we can't skip it
/// Skips serialization of Instant (no-op function).
///
/// # Errors
///
/// Never returns an error.
pub fn skip_serialize_borsh_instant<W: Write>(_obj: &Instant, _writer: &mut W) -> Result<()> {
    Ok(())
}

// skip deserialization of Instant - Instant doesn't implement Default so we can't skip it
/// Skips deserialization of Instant and returns current time.
///
/// # Warning
///
/// This function returns the current time instead of deserializing the original
/// instant value. This is a known limitation tracked in issue doge-145.
/// Do not use the deserialized instant for time-based comparisons or calculations.
///
/// # Errors
///
/// Never returns an error.
pub fn skip_deserialize_borsh_instant<R: Read>(_reader: &mut R) -> Result<Instant> {
    Ok(Instant::now())
}

/// Serializes a `DateTime<Utc>` as nanoseconds since the Unix epoch using
/// checked arithmetic to prevent overflow.
///
/// # Errors
/// * I/O errors while writing.
/// * Overflow converting the timestamp into nanoseconds (should be practically
///   impossible with current chrono range, but guarded for safety).
pub fn datetime_utc_to_borsh_nanos(obj: &DateTime<Utc>) -> Result<i128> {
    let secs = obj.timestamp();
    let sub_ns = obj.timestamp_subsec_nanos();

    if secs < 0 {
        return Err(Error::new(
            std::io::ErrorKind::InvalidInput,
            "negative timestamps not supported",
        ));
    }

    // Promote to i128 and compute total nanoseconds with overflow checks.
    let base = i128::from(secs)
        .checked_mul(1_000_000_000)
        .ok_or_else(|| Error::new(std::io::ErrorKind::InvalidData, "timestamp overflow"))?;
    let nanos = base
        .checked_add(i128::from(sub_ns))
        .ok_or_else(|| Error::new(std::io::ErrorKind::InvalidData, "timestamp overflow"))?;

    Ok(nanos)
}

pub fn serialize_borsh_datetime_utc<W: Write>(obj: &DateTime<Utc>, writer: &mut W) -> Result<()> {
    let nanos = datetime_utc_to_borsh_nanos(obj)?;
    nanos.serialize(writer)
}

/// Deserializes a `DateTime<Utc>` from nanoseconds since the Unix epoch.
///
/// # Errors
/// * I/O errors while reading.
/// * Overflow when converting nanoseconds back into (secs, nano_secs).
/// * Invalid chrono timestamp.
pub fn deserialize_borsh_datetime_utc<R: Read>(reader: &mut R) -> Result<DateTime<Utc>> {
    let nanos: i128 = BorshDeserialize::deserialize_reader(reader)?;

    let secs_i128 = nanos.div_euclid(1_000_000_000);
    let sub_ns_i128 = nanos.rem_euclid(1_000_000_000);

    let secs: i64 = secs_i128
        .try_into()
        .map_err(|_| Error::new(std::io::ErrorKind::InvalidData, "seconds out of range"))?;

    if secs < 0 {
        return Err(Error::new(
            std::io::ErrorKind::InvalidInput,
            "negative timestamps not supported",
        ));
    }

    let sub_ns: u32 = sub_ns_i128
        .try_into()
        .map_err(|_| Error::new(std::io::ErrorKind::InvalidData, "sub-ns out of range"))?;

    Utc.timestamp_opt(secs, sub_ns)
        .single()
        .ok_or_else(|| Error::new(std::io::ErrorKind::InvalidData, "invalid timestamp"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, NaiveDateTime};

    #[test]
    fn roundtrip_datetime() {
        let now = Utc::now();
        let mut buf = Vec::new();
        serialize_borsh_datetime_utc(&now, &mut buf).expect("Failed to serialize DateTime<Utc>");
        let decoded = deserialize_borsh_datetime_utc(&mut &buf[..])
            .expect("Failed to deserialize DateTime<Utc>");
        assert_eq!(now, decoded);
    }

    #[test]
    fn deserialize_overflow_secs() {
        // Build a nanos value whose seconds part exceeds i64::MAX
        let bad_secs: i128 = (i64::MAX as i128) + 1;
        let nanos: i128 = bad_secs * 1_000_000_000; // sub-ns = 0
        let mut buf = Vec::new();
        BorshSerialize::serialize(&nanos, &mut buf)
            .expect("Failed to serialize i128 nanos for overflow test");
        let err = deserialize_borsh_datetime_utc(&mut &buf[..])
            .expect_err("Expected error when deserializing out-of-range seconds");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn serialize_negative_should_fail() {
        let dt = Utc
            .timestamp_opt(-1, 999_999_999)
            .single()
            .expect("Failed to create DateTime<Utc> for negative timestamp test");
        let mut buf = Vec::new();
        let err = serialize_borsh_datetime_utc(&dt, &mut buf)
            .expect_err("Expected error when serializing negative timestamp");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    }

    #[test]
    fn roundtrip_unix_epoch() {
        let epoch = Utc
            .timestamp_opt(0, 0)
            .single()
            .expect("Failed to create DateTime<Utc> for unix epoch");
        let mut buf = Vec::new();
        serialize_borsh_datetime_utc(&epoch, &mut buf)
            .expect("Failed to serialize unix epoch DateTime<Utc>");
        let decoded = deserialize_borsh_datetime_utc(&mut &buf[..])
            .expect("Failed to deserialize unix epoch DateTime<Utc>");
        assert_eq!(epoch, decoded);
    }

    #[test]
    fn roundtrip_year_2038_boundary() {
        // 2038-01-19 03:14:07 UTC = i32::MAX seconds
        let secs_2038 = i32::MAX as i64; // 2_147_483_647
        let dt_2038 = Utc
            .timestamp_opt(secs_2038, 0)
            .single()
            .expect("Failed to create DateTime<Utc> for 2038 boundary");
        let mut buf = Vec::new();
        serialize_borsh_datetime_utc(&dt_2038, &mut buf)
            .expect("Failed to serialize DateTime<Utc> for 2038 boundary");
        let decoded = deserialize_borsh_datetime_utc(&mut &buf[..])
            .expect("Failed to deserialize DateTime<Utc> for 2038 boundary");
        assert_eq!(dt_2038, decoded);
    }

    #[test]
    fn roundtrip_max_datetime() {
        // Use chrono's documented maximum representable date-time.
        // If the constant is unavailable, build a near-max timestamp manually.
        let naive_max = NaiveDateTime::MAX - Duration::seconds(1);
        let max_dt = Utc.from_utc_datetime(&naive_max);
        let mut buf = Vec::new();
        serialize_borsh_datetime_utc(&max_dt, &mut buf)
            .expect("Failed to serialize max DateTime<Utc>");
        let decoded = deserialize_borsh_datetime_utc(&mut &buf[..])
            .expect("Failed to deserialize max DateTime<Utc>");
        assert_eq!(max_dt, decoded);
    }

    #[test]
    fn datetime_utc_to_borsh_nanos_matches_serialization_bytes() {
        let ts = Utc
            .timestamp_opt(1_735_689_600, 123_456_789)
            .single()
            .expect("timestamp should be valid");

        let nanos = datetime_utc_to_borsh_nanos(&ts).expect("nanos conversion should succeed");
        let mut buf = Vec::new();
        serialize_borsh_datetime_utc(&ts, &mut buf).expect("serialization should succeed");

        assert_eq!(
            buf,
            nanos.to_le_bytes().to_vec(),
            "Serialized bytes should match nanos i128 little-endian representation"
        );
    }
}
