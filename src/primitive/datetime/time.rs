use time::{Duration, OffsetDateTime, PrimitiveDateTime, UtcOffset};

pub type DateTime = OffsetDateTime;
pub use time::{Date, Time};

use super::TimeSpec;
use crate::{ProtocolError, Result, primitive, serialize::*};

impl super::DateTimeTools for DateTime {
    fn epoch() -> Self {
        DateTime::UNIX_EPOCH
    }

    /// Get the milliseconds unix timestamp as i64
    fn to_i64(&self) -> i64 {
        (self.unix_timestamp_nanos() / 1_000_000) as i64
    }

    /// Get the milliseconds unix timestamp as i32
    /// Errors if the timestamp is too big to fit
    fn to_i32(&self) -> Result<i32> {
        ((self.unix_timestamp_nanos() / 1_000_000) as i64)
            .try_into()
            .map_err(|_| ProtocolError::TimeStampOverflow)
    }

    fn from_i64(timestamp: i64) -> Result<Self> {
        DateTime::from_unix_timestamp_nanos((timestamp as i128) * 1_000_000)
            .map_err(|_| ProtocolError::TimestampOutOfRange(timestamp))
    }
}

impl Serialize for OffsetDateTime {
    fn serialize(&self) -> Result<Vec<u8>> {
        let mut values: Vec<u8> = Vec::new();

        values.extend(i32::serialize(&self.date().to_julian_day())?);

        let duration = self.time() - Time::MIDNIGHT;
        let time = duration.whole_milliseconds();

        values.extend(i32::serialize(&(time as i32))?);

        if self.offset().is_utc() {
            values.extend(u8::serialize(&(TimeSpec::UTC as u8))?);
        } else {
            values.extend(u8::serialize(&(TimeSpec::OffsetFromUTC as u8))?);
            values.extend(i32::serialize(&self.offset().whole_seconds())?);
        }

        Ok(values)
    }
}

impl Deserialize for OffsetDateTime {
    fn parse(b: &[u8]) -> Result<(usize, Self)> {
        let (_, julian_day) = i32::parse(&b[0..4])?;
        let (_, millis_of_day) = i32::parse(&b[4..8])?;
        let (_, zone) = u8::parse(&b[8..9])?;

        let mut pos = 9;

        let zone = TimeSpec::from(zone as i8);

        // Default to unix epoch when one of these is set to -1
        if julian_day == -1 || millis_of_day == -1 {
            return Ok((pos, OffsetDateTime::UNIX_EPOCH));
        }

        let offset = match zone {
            TimeSpec::UTC => UtcOffset::UTC,
            TimeSpec::LocalUnknown | TimeSpec::LocalStandard | TimeSpec::LocalDST => {
                UtcOffset::current_local_offset().unwrap_or_else(|_| {
                    tracing::warn!("could not get local offset defaulting to utc");
                    UtcOffset::UTC
                })
            }
            TimeSpec::OffsetFromUTC => {
                let (_, tmp_offset) = i32::parse(&b[9..13])?;
                pos += 4;
                UtcOffset::from_whole_seconds(tmp_offset).unwrap_or(UtcOffset::UTC)
            }
        };

        let date = Date::from_julian_day(julian_day)?;

        let duration = Duration::milliseconds(millis_of_day as i64);
        let time = Time::MIDNIGHT + duration;

        let primitivedatetime = PrimitiveDateTime::new(date, time);
        let datetime = primitivedatetime.assume_offset(offset);

        Ok((pos, datetime))
    }
}

impl VariantType for OffsetDateTime {
    const TYPE: u32 = primitive::QDATETIME;
}

impl Serialize for Date {
    fn serialize(&self) -> Result<Vec<std::primitive::u8>> {
        let mut values: Vec<u8> = Vec::new();

        values.extend(i32::serialize(&self.to_julian_day())?);

        Ok(values)
    }
}

impl Deserialize for Date {
    fn parse(b: &[std::primitive::u8]) -> Result<(std::primitive::usize, Self)> {
        let (_, julian_day) = i32::parse(&b[0..4])?;
        let date = Date::from_julian_day(julian_day)?;

        Ok((4, date))
    }
}

impl VariantType for Date {
    const TYPE: u32 = primitive::QDATE;
}

impl Serialize for Time {
    fn serialize(&self) -> Result<Vec<std::primitive::u8>> {
        let mut values: Vec<u8> = Vec::new();

        let duration = *self - Time::MIDNIGHT;
        let time = duration.whole_milliseconds();

        values.extend(i32::serialize(&(time as i32))?);

        Ok(values)
    }
}

impl Deserialize for Time {
    fn parse(b: &[std::primitive::u8]) -> Result<(std::primitive::usize, Self)> {
        let (_, millis_of_day) = i32::parse(&b[0..4])?;

        let duration = Duration::milliseconds(millis_of_day as i64);
        let time = Time::MIDNIGHT + duration;

        Ok((4, time))
    }
}

impl VariantType for Time {
    const TYPE: u32 = primitive::QTIME;
}

#[cfg(test)]
mod tests {
    use crate::primitive::DateTimeTools;

    use super::*;

    #[test]
    pub fn datetime_serialize_unix() {
        let ts: i64 = 1582110000000;
        let timestamp = <DateTime as primitive::DateTimeTools>::from_i64(ts).unwrap();
        let datetime = DateTime::parse(
            "2020-02-19 11:00 +0000",
            time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute] [offset_hour sign:mandatory][offset_minute]"
            ),
        )
        .unwrap();

        assert_eq!(datetime, timestamp);
        assert_eq!(timestamp.to_i64(), ts);
    }

    #[test]
    pub fn datetime_serialize_offset() {
        let datetime = DateTime::parse(
            "2020-02-19 13:00 +0200",
            time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute] [offset_hour sign:mandatory][offset_minute]"
            ),
        )
        .unwrap();

        let sers = datetime.serialize().unwrap();
        let bytes = vec![0, 37, 133, 19, 2, 202, 28, 128, 3, 0, 0, 28, 32];

        assert_eq!(sers, bytes)
    }

    #[test]
    pub fn datetime_serialize_utc() {
        let datetime = DateTime::parse(
            "2020-02-19 13:00 +0000",
            time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute] [offset_hour sign:mandatory][offset_minute]"
            ),
        )
        .unwrap();

        let sers = datetime.serialize().unwrap();
        let bytes = vec![0, 37, 133, 19, 2, 202, 28, 128, 2];

        assert_eq!(sers, bytes)
    }

    #[test]
    pub fn datetime_deserialize_offset() {
        let datetime = DateTime::parse(
            "2020-02-19 13:00 +0200",
            time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute] [offset_hour sign:mandatory][offset_minute]"
            ),
        )
        .unwrap();

        let bytes = vec![0, 37, 133, 19, 2, 202, 28, 128, 3, 0, 0, 28, 32];
        let (_, res): (usize, DateTime) = Deserialize::parse(&bytes).unwrap();

        assert_eq!(res, datetime)
    }

    #[test]
    pub fn datetime_deserialize_utc() {
        let datetime = DateTime::parse(
            "2020-02-19 13:00 +0000",
            time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute] [offset_hour sign:mandatory][offset_minute]"
            ),
        )
        .unwrap();

        let bytes = vec![0, 37, 133, 19, 2, 202, 28, 128, 2];
        let (_, res): (usize, DateTime) = Deserialize::parse(&bytes).unwrap();

        assert_eq!(res, datetime)
    }

    #[test]
    pub fn datetime_deserialize_epoch() {
        let datetime = DateTime::UNIX_EPOCH;

        let bytes = vec![0, 37, 133, 19, 0xff, 0xff, 0xff, 0xff, 3, 0, 0, 28, 32];
        let (_, res): (usize, DateTime) = Deserialize::parse(&bytes).unwrap();

        let bytes = vec![0xff, 0xff, 0xff, 0xff, 2, 202, 28, 128, 3, 0, 0, 28, 32];
        let (_, res2): (usize, DateTime) = Deserialize::parse(&bytes).unwrap();

        assert_eq!(res, datetime);
        assert_eq!(res2, datetime)
    }
}
