use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    // Run only during a synchronous parser call on its caller's test thread.
    static LARGEST: Cell<Option<usize>> = const { Cell::new(None) };
}

#[global_allocator]
static ALLOCATOR: AllocationProbe = AllocationProbe;

pub struct AllocationProbe;

impl AllocationProbe {
    pub fn run<T>(f: impl FnOnce() -> T) -> (T, usize) {
        LARGEST.with(|cell| {
            assert_eq!(cell.replace(Some(0)), None);
            let value = f();
            (value, cell.replace(None).unwrap())
        })
    }

    fn observe(size: usize) {
        let _ = LARGEST.try_with(|cell| {
            if let Some(previous) = cell.get() {
                cell.set(Some(previous.max(size)));
            }
        });
    }
}

// SAFETY: this test-only observer forwards every pointer, layout, new size,
// and return value unchanged to System. Its TLS counter allocates no memory.
unsafe impl GlobalAlloc for AllocationProbe {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::observe(layout.size());
        // SAFETY: GlobalAlloc's caller supplies a valid allocation layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::observe(layout.size());
        // SAFETY: GlobalAlloc's caller supplies a valid allocation layout.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        Self::observe(new_size);
        // SAFETY: the original allocation was made by System using this layout.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: this pointer and layout were allocated by System.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum MetadataList {
    RowGroups,
    Schema,
    Columns,
    KeyValues,
}

impl MetadataList {
    pub const ALL: [Self; 4] = [
        Self::RowGroups,
        Self::Schema,
        Self::Columns,
        Self::KeyValues,
    ];
}

// Tiny deterministic Compact Thrift fixtures. The ordinary writer cannot emit
// the deliberately inconsistent counts, so encode just the required fields.
// A footer with zero row groups is also used as the well-formed control.
pub fn footer_fixture(list: MetadataList, count: u32, padded: bool) -> Vec<u8> {
    let mut footer = vec![0x15, 2, 0x19]; // version = 1, schema field header
    if !matches!(list, MetadataList::Schema) {
        footer.extend([
            0x2c, // FileMetadata.schema: list<struct>, 2 elements
            0x48, 1, b'r', 0x15, 2, 0, // root: name = r, num_children = 1, stop
            0x15, 12, 0x25, 0, 0x18, 1, b'c', 0, // leaf: BYTE_ARRAY, REQUIRED, name = c, stop
            0x16, 0,    // FileMetadata.num_rows = 0
            0x19, // FileMetadata.row_groups field header
        ]);
    }
    match list {
        MetadataList::RowGroups | MetadataList::Schema => {}
        MetadataList::Columns => footer.extend([0x1c, 0x19]), // one row group, columns header
        MetadataList::KeyValues => footer.extend([0x0c, 0x19]), // zero row groups, key-values header
    }
    // Encode a Compact Protocol list<struct>, using the extended count form
    // above 14 (base-128 unsigned varint).
    if count < 15 {
        footer.push((count as u8) << 4 | 0x0c);
    } else {
        footer.push(0xfc);
        let mut rest = count;
        while rest >= 128 {
            footer.push((rest & 0x7f) as u8 | 0x80);
            rest >>= 7;
        }
        footer.push(rest as u8);
    }
    // One stop byte per empty struct satisfies the wire-size check, but
    // leaves required fields invalid. The missing-field check occurs later.
    if padded {
        footer.resize(footer.len() + count as usize, 0);
    }
    footer.push(0);
    footer
}
