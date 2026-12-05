//! Offline range admission and metadata allocation probes. Not a runtime API.

use std::future::Future;
use std::ops::Range;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use bytes::Bytes;
use parquet::arrow::arrow_reader::ArrowReaderOptions;
use parquet::arrow::async_reader::AsyncFileReader;
use parquet::errors::{ParquetError, Result};
use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataReader, RowGroupMetaData};

mod support;
use support::{AllocationProbe, MetadataList, footer_fixture};

struct Budget {
    limit: usize,
    used: AtomicUsize,
}

impl Budget {
    fn reserve(self: &Arc<Self>, len: usize) -> Result<Charge> {
        self.used
            .try_update(Relaxed, Relaxed, |used| {
                used.checked_add(len).filter(|&total| total <= self.limit)
            })
            .map_err(|_| ParquetError::General("range budget exceeded".into()))?;
        Ok(Charge(Arc::clone(self), len))
    }
}

struct Charge(Arc<Budget>, usize);

impl Drop for Charge {
    fn drop(&mut self) {
        self.0.used.fetch_sub(self.1, Relaxed);
    }
}

// Bytes retains the owner even when cloned or sliced. Field drop order frees
// the backing allocation before releasing its charge.
struct OwnedRange {
    bytes: Box<[u8]>,
    _charge: Charge,
}

impl AsRef<[u8]> for OwnedRange {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

struct LocalRanges {
    file: Vec<u8>,
    fetched: Vec<Range<u64>>,
    budget: Arc<Budget>,
}

impl LocalRanges {
    fn new(file: Vec<u8>, limit: usize) -> Self {
        Self {
            file,
            fetched: Vec::new(),
            budget: Arc::new(Budget {
                limit,
                used: AtomicUsize::new(0),
            }),
        }
    }

    fn read_range(&mut self, range: Range<u64>) -> Result<Bytes> {
        let invalid = || ParquetError::General("range outside file".into());
        let start = usize::try_from(range.start).map_err(|_| invalid())?;
        let end = usize::try_from(range.end).map_err(|_| invalid())?;
        let source = self.file.get(start..end).ok_or_else(invalid)?;
        let charge = self.budget.reserve(source.len())?;
        self.fetched.push(range);
        Ok(Bytes::from_owner(OwnedRange {
            bytes: source.into(),
            _charge: charge,
        }))
    }

    async fn footer_bytes(&mut self, metadata_budget: usize) -> Result<Bytes> {
        // Four magic bytes at the start, eight at the end for length and magic.
        let len = self.file.len() as u64;
        if len < 12 {
            return Err(ParquetError::General("missing footer trailer".into()));
        }
        let footer_end = len - 8;
        let footer_len = {
            let trailer = self.get_bytes(footer_end..len).await?;
            if &trailer[4..] != b"PAR1" {
                return Err(ParquetError::General("invalid footer magic".into()));
            }
            u32::from_le_bytes(trailer[..4].try_into().unwrap()) as u64
        };
        let start = footer_end
            .checked_sub(footer_len)
            .filter(|&start| start >= 4 && footer_len != 0)
            .ok_or_else(|| ParquetError::General("invalid footer range".into()))?;
        if footer_len > metadata_budget as u64 {
            return Err(ParquetError::General("footer budget exceeded".into()));
        }
        self.get_bytes(start..footer_end).await
    }
}

impl AsyncFileReader for LocalRanges {
    fn get_bytes(
        &mut self,
        range: Range<u64>,
    ) -> Pin<Box<dyn Future<Output = Result<Bytes>> + Send + '_>> {
        Box::pin(async move { self.read_range(range) })
    }

    fn get_metadata<'a>(
        &'a mut self,
        _: Option<&'a ArrowReaderOptions>,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<ParquetMetaData>>> + Send + 'a>> {
        // Fail closed. Stock decode_metadata is used in the probe only,
        // not behind a budgeted reader: it has no admission hook.
        Box::pin(async {
            Err(ParquetError::General(
                "metadata parser admission is not available".into(),
            ))
        })
    }
}

fn file_with_footer(body: &[u8]) -> Vec<u8> {
    let mut file = b"PAR1".to_vec();
    file.extend_from_slice(body);
    file.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
    file.extend_from_slice(b"PAR1");
    file
}

#[tokio::test]
async fn charge_survives_byte_slices_and_refuses_before_copy() {
    let mut reader = LocalRanges::new(vec![0; 128], 64);
    let bytes = reader.get_bytes(0..64).await.unwrap();
    let slice = bytes.slice(1..2);
    drop(bytes);
    assert_eq!(reader.budget.used.load(Relaxed), 64);
    let error = reader.get_bytes(64..65).await.unwrap_err();
    assert!(error.to_string().contains("range budget exceeded"));
    assert_eq!(reader.fetched.as_slice(), std::slice::from_ref(&(0..64)));
    drop(slice);
    assert_eq!(reader.budget.used.load(Relaxed), 0);
    assert_eq!(reader.get_bytes(64..65).await.unwrap().len(), 1);
    assert_eq!(reader.budget.used.load(Relaxed), 0);
}

#[tokio::test]
async fn oversized_footer_refused_before_its_range() {
    let body = [0; 65];
    let mut reader = LocalRanges::new(file_with_footer(&body), 65);
    let error = reader.footer_bytes(64).await.unwrap_err();
    assert!(error.to_string().contains("footer budget exceeded"));
    assert_eq!(reader.fetched.as_slice(), std::slice::from_ref(&(69..77)));
    assert_eq!(reader.budget.used.load(Relaxed), 0);

    // Same in-file range is admitted exactly at the configured limit.
    let footer = reader.footer_bytes(65).await.unwrap();
    assert_eq!(&footer[..], &body);
    assert_eq!(reader.fetched.as_slice(), &[69..77, 69..77, 4..69]);
    assert_eq!(reader.budget.used.load(Relaxed), 65);
    drop(footer);
    assert_eq!(reader.budget.used.load(Relaxed), 0);
}

#[tokio::test]
async fn stock_metadata_parser_has_unadmitted_allocations_in_small_footers() {
    const BUDGET: usize = 1024;
    const ITEMS: u32 = 512;
    let valid = footer_fixture(MetadataList::RowGroups, 0, false);
    let control = ParquetMetaDataReader::decode_metadata(&valid).unwrap();
    assert_eq!(control.num_row_groups(), 0);
    // Wire-only counts can exceed the remaining input or fit it with just
    // one byte per element. Both cases enter the same parser API.
    for list in MetadataList::ALL {
        for padded in [false, true] {
            let body = footer_fixture(list, ITEMS, padded);
            assert!(body.len() < BUDGET);
            let mut reader = LocalRanges::new(file_with_footer(&body), BUDGET);
            let footer = reader.footer_bytes(BUDGET).await.unwrap();
            let (result, largest) =
                AllocationProbe::run(|| ParquetMetaDataReader::decode_metadata(&footer));
            let error = result.unwrap_err().to_string();
            assert_eq!(reader.budget.used.load(Relaxed), body.len());
            eprintln!(
                "{list:?} padded={padded}: footer={} largest allocation={largest}: {error}",
                body.len()
            );
            match (list, padded) {
                (MetadataList::RowGroups, true) => {
                    assert!(error.contains("Required field columns"), "{error}");
                    assert_eq!(
                        largest,
                        ITEMS as usize * std::mem::size_of::<RowGroupMetaData>()
                    );
                }
                (MetadataList::Schema | MetadataList::KeyValues, true) => {
                    assert!(error.contains("Required field"), "{error}");
                    assert!(largest > BUDGET, "{largest}");
                }
                (MetadataList::Columns, _) => {
                    assert!(error.contains("Column count mismatch"), "{error}");
                    assert!(largest <= BUDGET, "{largest}");
                }
                (_, false) => {
                    assert!(error.contains("exceeds remaining input"), "{error}");
                    assert!(largest <= BUDGET, "{largest}");
                }
            }
        }
    }
}
