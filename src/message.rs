use bracket_color::{hsv::HSV, rgb::RGB};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug, Clone)]
pub enum Control {
    Bool { value: bool },
    Float { value: f32, min: f32, max: f32 },
    Int { value: i64, min: i64, max: i64 },
    Color(RGB),
}
impl Control {
    pub async fn read_from_pico<R>(r: &mut R) -> tokio::io::Result<Self>
    where
        R: AsyncReadExt + Unpin,
    {
        Ok(match r.read_u8().await? {
            // bool:
            0 => Self::Bool {
                value: r.read_u8().await? != 0,
            },

            // float:
            1 => {
                let value = r.read_f32_le().await?;
                let min = r.read_f32_le().await?;
                let max = r.read_f32_le().await?;

                Self::Float { value, min, max }
            }

            // int:
            2 => {
                let value = r.read_i64_le().await?;
                let min = r.read_i64_le().await?;
                let max = r.read_i64_le().await?;

                Self::Int { value, min, max }
            }

            // color:
            3 => {
                let rgb = HSV::from_f32(
                    r.read_f32_le().await? / 360.,
                    r.read_f32_le().await?,
                    r.read_f32_le().await?,
                )
                .to_rgb();

                Self::Color(rgb)
            }

            t => Err(tokio::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Invalid control type {t}"),
            ))?,
        })
    }

    pub async fn write_to_pico<W>(&self, w: &mut W) -> tokio::io::Result<()>
    where
        W: AsyncWriteExt + Unpin,
    {
        match self {
            Control::Bool { value } => w.write_u8(if *value { 1 } else { 0 }).await,
            Control::Float { value, .. } => w.write_f32_le(*value).await,
            Control::Int { value, .. } => w.write_i64_le(*value).await,
            Control::Color(rgb) => {
                let hsv = rgb.to_hsv();
                w.write_f32_le(hsv.h * 360.).await?;
                w.write_f32_le(hsv.s).await?;
                w.write_f32_le(hsv.v).await
            }
        }
    }
}

pub async fn read_string<R>(w: &mut R) -> tokio::io::Result<String>
where
    R: AsyncReadExt + Unpin,
{
    let len = w.read_u16_le().await? as usize;
    let mut buf = vec![0; len];

    buf.resize(len, 0);
    w.read_exact(&mut buf).await?;

    let name = String::from_utf8(buf)
        .map_err(|_| tokio::io::Error::new(std::io::ErrorKind::InvalidData, "Not valid utf-8"))?;

    Ok(name)
}

pub async fn write_string<W>(w: &mut W, s: &str) -> tokio::io::Result<()>
where
    W: AsyncWriteExt + Unpin,
{
    w.write_u16_le(s.len() as u16).await?;
    w.write_all(s.as_bytes()).await?;

    Ok(())
}
