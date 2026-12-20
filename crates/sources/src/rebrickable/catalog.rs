//! Streaming readers for Rebrickable catalog CSV dumps.
//!
//! "Streaming" means rows are read one at a time from the file: we never load
//! the whole (tens of thousands of rows) file in memory. Each reader returns
//! an iterator; the caller typically inserts rows into the database in
//! batches as they come.
//!
//! Files may be plain CSV or gzip-compressed (`.csv.gz`, as published).
//! We detect gzip from the first two bytes (`1f 8b`), not from the file name.
//!
//! Columns are matched **by header name**, so extra or reordered columns in
//! future dumps do not break us.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use flate2::read::GzDecoder;
use serde::Deserialize;

use crate::SourceError;

/// One row of `sets.csv`: `set_num,name,year,theme_id,num_parts,img_url`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SetRow {
    /// e.g. `"75192-1"`
    pub set_num: String,
    pub name: String,
    pub year: i32,
    pub theme_id: u32,
    pub num_parts: u32,
    /// Empty in the file when there is no image.
    #[serde(deserialize_with = "empty_as_none")]
    pub img_url: Option<String>,
}

/// One row of `themes.csv`: `id,name,parent_id` (`parent_id` empty for
/// top-level themes).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ThemeRow {
    pub id: u32,
    pub name: String,
    pub parent_id: Option<u32>,
}

/// Treats an empty CSV cell as `None` for string columns.
fn empty_as_none<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value: Option<String> = Option::deserialize(deserializer)?;
    Ok(value.filter(|v| !v.trim().is_empty()))
}

/// Wraps `reader` in a gzip decoder if the data starts with the gzip magic
/// bytes, otherwise returns it as-is.
pub fn maybe_gunzip<R: Read + 'static>(reader: R) -> Result<Box<dyn Read>, SourceError> {
    let mut buffered = BufReader::new(reader);
    // `fill_buf` lets us *peek* at the first bytes without consuming them.
    let is_gzip = buffered.fill_buf()?.starts_with(&[0x1f, 0x8b]);
    if is_gzip {
        Ok(Box::new(GzDecoder::new(buffered)))
    } else {
        Ok(Box::new(buffered))
    }
}

/// Generic streaming CSV reader: one `T` per row.
fn read_rows<T, R>(reader: R) -> Result<impl Iterator<Item = Result<T, SourceError>>, SourceError>
where
    T: serde::de::DeserializeOwned,
    R: Read + 'static,
{
    let input = maybe_gunzip(reader)?;
    let csv_reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_reader(input);
    Ok(csv_reader
        .into_deserialize::<T>()
        .map(|row| row.map_err(SourceError::from)))
}

/// Reads `sets.csv` or `sets.csv.gz` from any reader, row by row.
pub fn read_sets<R: Read + 'static>(
    reader: R,
) -> Result<impl Iterator<Item = Result<SetRow, SourceError>>, SourceError> {
    read_rows(reader)
}

/// Reads `themes.csv` or `themes.csv.gz` from any reader, row by row.
pub fn read_themes<R: Read + 'static>(
    reader: R,
) -> Result<impl Iterator<Item = Result<ThemeRow, SourceError>>, SourceError> {
    read_rows(reader)
}

/// Convenience: opens a sets dump from disk.
pub fn read_sets_file(
    path: &Path,
) -> Result<impl Iterator<Item = Result<SetRow, SourceError>>, SourceError> {
    read_sets(File::open(path)?)
}

/// Convenience: opens a themes dump from disk.
pub fn read_themes_file(
    path: &Path,
) -> Result<impl Iterator<Item = Result<ThemeRow, SourceError>>, SourceError> {
    read_themes(File::open(path)?)
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;

    /// Small fixture with the documented header. Values written by hand.
    /// Note the quoted name containing a comma, and an empty `img_url`.
    const SETS_CSV: &str = "\
set_num,name,year,theme_id,num_parts,img_url
75192-1,Millennium Falcon,2017,171,7541,https://cdn.rebrickable.com/media/sets/75192-1.jpg
10294-1,\"Titanic, the ship\",2021,721,9092,
";

    const THEMES_CSV: &str = "\
id,name,parent_id
158,Star Wars,
171,Ultimate Collector Series,158
";

    fn gzip(text: &str) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(text.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn reads_plain_sets_csv() {
        let rows: Vec<SetRow> = read_sets(Cursor::new(SETS_CSV))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].set_num, "75192-1");
        assert_eq!(rows[0].num_parts, 7541);
        assert!(rows[0].img_url.is_some());
        assert_eq!(rows[1].name, "Titanic, the ship");
        assert_eq!(rows[1].img_url, None);
    }

    #[test]
    fn reads_gzipped_sets_csv() {
        let rows: Vec<SetRow> = read_sets(Cursor::new(gzip(SETS_CSV)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].year, 2021);
    }

    #[test]
    fn reads_themes_with_optional_parent() {
        let rows: Vec<ThemeRow> = read_themes(Cursor::new(gzip(THEMES_CSV)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows[0],
            ThemeRow {
                id: 158,
                name: "Star Wars".into(),
                parent_id: None
            }
        );
        assert_eq!(rows[1].parent_id, Some(158));
    }

    #[test]
    fn extra_and_reordered_columns_are_fine() {
        let csv = "name,set_num,new_column,year,theme_id,num_parts,img_url\nFalcon,75192-1,x,2017,171,7541,\n";
        let row = read_sets(Cursor::new(csv))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(row.set_num, "75192-1");
    }

    #[test]
    fn a_bad_row_is_an_error_but_does_not_stop_the_stream() {
        let csv =
            "set_num,name,year,theme_id,num_parts,img_url\n1-1,A,notayear,1,1,\n2-1,B,2020,1,1,\n";
        let results: Vec<_> = read_sets(Cursor::new(csv)).unwrap().collect();
        assert!(results[0].is_err());
        assert_eq!(results[1].as_ref().unwrap().set_num, "2-1");
    }
}
