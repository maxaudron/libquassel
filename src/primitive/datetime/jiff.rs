use jiff::{
    Span, Timestamp, Unit, ZonedDateTime, civil,
    tz::{Offset, TimeZone},
};
use julianday::JulianDay;

pub type DateTime = ZonedDateTime;
pub use jiff::civil::{Date, Time};

use super::TimeSpec;
use crate::{ProtocolError, Result, primitive, serialize::*};

impl super::DateTimeTools for ZonedDateTime {
    fn epoch() -> Self {
        ZonedDateTime::UNIX_EPOCH
    }

    /// Get the milliseconds unix timestamp as i64
    fn to_i64(&self) -> i64 {
        self.timestamp().as_millisecond()
    }

    /// Get the milliseconds unix timestamp as i32
    /// Errors if the timestamp is too big to fit
    fn to_i32(&self) -> Result<i32> {
        (self.timestamp().as_millisecond())
            .try_into()
            .map_err(|_| ProtocolError::TimeStampOverflow)
    }

    fn from_i64(timestamp: i64) -> Result<Self> {
        Ok(DateTime::new(
            Timestamp::from_nanosecond((timestamp as i128) * 1_000_000)
                .map_err(|_| ProtocolError::TimestampOutOfRange(timestamp))?,
            TimeZone::UTC,
        ))
    }
}

impl Serialize for ZonedDateTime {
    fn serialize(&self) -> Result<Vec<u8>> {
        let mut values: Vec<u8> = Vec::new();

        values.extend(i32::serialize(&JulianDay::from(self.date()).into())?);

        let duration = self.time().since(Time::default())?;
        let time = duration.total(Unit::Millisecond)?;

        values.extend(i32::serialize(&(time as i32))?);

        if self.offset().is_zero() {
            values.extend(u8::serialize(&(TimeSpec::UTC as u8))?);
        } else {
            values.extend(u8::serialize(&(TimeSpec::OffsetFromUTC as u8))?);
            values.extend(i32::serialize(&self.offset().seconds())?);
        }

        Ok(values)
    }
}

impl Deserialize for ZonedDateTime {
    fn parse(b: &[u8]) -> Result<(usize, Self)> {
        let (_, julian_day) = i32::parse(&b[0..4])?;
        let (_, millis_of_day) = i32::parse(&b[4..8])?;
        let (_, zone) = u8::parse(&b[8..9])?;

        let mut pos = 9;

        let zone = TimeSpec::from(zone as i8);

        // Default to unix epoch when one of these is set to -1
        if julian_day == -1 || millis_of_day == -1 {
            return Ok((pos, ZonedDateTime::UNIX_EPOCH));
        }

        let timezone = match zone {
            TimeSpec::UTC => TimeZone::UTC,
            TimeSpec::LocalUnknown | TimeSpec::LocalStandard | TimeSpec::LocalDST => TimeZone::system(),
            TimeSpec::OffsetFromUTC => {
                let (_, tmp_offset) = i32::parse(&b[9..13])?;
                pos += 4;
                Offset::from_seconds(tmp_offset)
                    .unwrap_or(Offset::UTC)
                    .to_time_zone()
            }
        };

        let date = Date::from(JulianDay::new(julian_day));

        let duration = Span::new().milliseconds(millis_of_day);
        let time = Time::default() - duration;

        let primitivedatetime = civil::DateTime::from_parts(date, time);
        let datetime = primitivedatetime.to_zoned_datetime(timezone)?;

        Ok((pos, datetime))
    }
}

impl VariantType for ZonedDateTime {
    const TYPE: u32 = primitive::QDATETIME;
}

impl Serialize for Date {
    fn serialize(&self) -> Result<Vec<std::primitive::u8>> {
        let mut values: Vec<u8> = Vec::new();

        values.extend(i32::serialize(&JulianDay::from(*self).into())?);

        Ok(values)
    }
}

impl Deserialize for Date {
    fn parse(b: &[std::primitive::u8]) -> Result<(std::primitive::usize, Self)> {
        let (_, julian_day) = i32::parse(&b[0..4])?;
        let date = Date::from(JulianDay::new(julian_day));

        Ok((4, date))
    }
}

impl VariantType for Date {
    const TYPE: u32 = primitive::QDATE;
}

impl Serialize for Time {
    fn serialize(&self) -> Result<Vec<std::primitive::u8>> {
        let mut values: Vec<u8> = Vec::new();

        let duration = *self - Time::default();
        let time = duration.get_milliseconds();

        values.extend(i32::serialize(&(time as i32))?);

        Ok(values)
    }
}

impl Deserialize for Time {
    fn parse(b: &[std::primitive::u8]) -> Result<(std::primitive::usize, Self)> {
        let (_, millis_of_day) = i32::parse(&b[0..4])?;

        let duration = Span::new().milliseconds(millis_of_day);
        let time = Time::default() + duration;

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
        let datetime: ZonedDateTime = "2020-02-19T11:00+0000[UTC]".parse().unwrap();

        assert_eq!(datetime, timestamp);
        assert_eq!(timestamp.to_i64(), ts);
    }

    #[test]
    pub fn datetime_serialize_offset() {
        let datetime: ZonedDateTime = "2020-02-19T13:00+0200[+0200]".parse().unwrap();

        let sers = datetime.serialize().unwrap();
        let bytes = vec![0, 37, 133, 19, 2, 202, 28, 128, 3, 0, 0, 28, 32];

        assert_eq!(bytes, sers)
    }

    #[test]
    pub fn datetime_serialize_utc() {
        let datetime: ZonedDateTime = "2020-02-19T13:00+0000[+0000]".parse().unwrap();

        let sers = datetime.serialize().unwrap();
        let bytes = vec![0, 37, 133, 19, 2, 202, 28, 128, 2];

        assert_eq!(bytes, sers)
    }

    #[test]
    pub fn datetime_deserialize_offset() {
        let datetime: ZonedDateTime = "2020-02-19T11:00+0200[+0200]".parse().unwrap();

        let bytes = vec![0, 37, 133, 19, 2, 202, 28, 128, 3, 0, 0, 28, 32];
        let (_, res): (usize, DateTime) = Deserialize::parse(&bytes).unwrap();

        assert_eq!(datetime, res)
    }

    #[test]
    pub fn datetime_deserialize_utc() {
        let datetime: ZonedDateTime = "2020-02-19T11:00+0000[UTC]".parse().unwrap();

        let bytes = vec![0, 37, 133, 19, 2, 202, 28, 128, 2];
        let (_, res): (usize, DateTime) = Deserialize::parse(&bytes).unwrap();

        assert_eq!(datetime, res)
    }

    #[test]
    pub fn datetime_deserialize_epoch() {
        let datetime = DateTime::UNIX_EPOCH;

        let bytes = vec![0, 37, 133, 19, 0xff, 0xff, 0xff, 0xff, 3, 0, 0, 28, 32];
        let (_, res): (usize, DateTime) = Deserialize::parse(&bytes).unwrap();

        let bytes = vec![0xff, 0xff, 0xff, 0xff, 2, 202, 28, 128, 3, 0, 0, 28, 32];
        let (_, res2): (usize, DateTime) = Deserialize::parse(&bytes).unwrap();

        assert_eq!(datetime, res);
        assert_eq!(datetime, res2)
    }
}
