#![no_std]

use allocator::{AllocError, AllocResult, BaseAllocator, ByteAllocator, PageAllocator};
use core::{alloc::Layout, ptr::NonNull};

/// A double-ended early allocator: bytes grow upwards, pages downwards.
/// Byte storage is reclaimed when its last live allocation is released.
/// Page storage (including alignment gaps) is deliberately never reclaimed.
pub struct EarlyAllocator<const SIZE: usize> {
    start: usize,
    end: usize,
    b_pos: usize,
    p_pos: usize,
    count: usize,
}

impl<const SIZE: usize> EarlyAllocator<SIZE> {
    pub const fn new() -> Self {
        Self {
            start: 0,
            end: 0,
            b_pos: 0,
            p_pos: 0,
            count: 0,
        }
    }

    fn align_up(pos: usize, align: usize) -> Option<usize> {
        pos.checked_add(align - 1).map(|n| n & !(align - 1))
    }
}

impl<const SIZE: usize> BaseAllocator for EarlyAllocator<SIZE> {
    fn init(&mut self, start: usize, size: usize) {
        assert!(SIZE.is_power_of_two());
        let end = start.checked_add(size).expect("allocator region overflow") & !(SIZE - 1);
        assert!(start <= end, "allocator region has no usable space");
        self.start = start;
        self.end = end;
        self.b_pos = start;
        self.p_pos = end;
        self.count = 0;
    }

    fn add_memory(&mut self, start: usize, size: usize) -> AllocResult {
        let end = start.checked_add(size).ok_or(AllocError::InvalidParam)?;
        if start < self.end && end > self.start {
            return Err(AllocError::MemoryOverlap);
        }
        // A single bump range can only grow contiguously. Extending after
        // page allocations would create a hole in its reserved page region.
        if start != self.end || self.p_pos != self.end || size == 0 || end % SIZE != 0 {
            return Err(AllocError::InvalidParam);
        }
        self.end = end;
        self.p_pos = end;
        Ok(())
    }
}

impl<const SIZE: usize> ByteAllocator for EarlyAllocator<SIZE> {
    fn alloc(&mut self, layout: Layout) -> AllocResult<NonNull<u8>> {
        let start =
            Self::align_up(self.b_pos.max(1), layout.align()).ok_or(AllocError::NoMemory)?;
        let end = start
            .checked_add(layout.size().max(1))
            .ok_or(AllocError::NoMemory)?;
        if end > self.p_pos {
            return Err(AllocError::NoMemory);
        }
        let next_count = self.count.checked_add(1).ok_or(AllocError::NoMemory)?;
        let ptr = NonNull::new(start as *mut u8).ok_or(AllocError::NoMemory)?;
        self.b_pos = end;
        self.count = next_count;
        Ok(ptr)
    }

    fn dealloc(&mut self, pos: NonNull<u8>, _layout: Layout) {
        // As with GlobalAlloc, the caller must release a valid live allocation
        // exactly once. Individual free-list bookkeeping is not provided.
        assert!(self.count > 0);
        assert!((self.start..self.b_pos).contains(&(pos.as_ptr() as usize)));
        self.count -= 1;
        if self.count == 0 {
            self.b_pos = self.start;
        }
    }

    fn total_bytes(&self) -> usize {
        self.end - self.start
    }
    fn used_bytes(&self) -> usize {
        self.b_pos - self.start
    }
    fn available_bytes(&self) -> usize {
        self.p_pos - self.b_pos
    }
}

impl<const SIZE: usize> PageAllocator for EarlyAllocator<SIZE> {
    const PAGE_SIZE: usize = SIZE;

    fn alloc_pages(&mut self, num_pages: usize, align_pow2: usize) -> AllocResult<usize> {
        if num_pages == 0 || !align_pow2.is_power_of_two() || align_pow2 < SIZE {
            return Err(AllocError::InvalidParam);
        }
        let bytes = num_pages.checked_mul(SIZE).ok_or(AllocError::NoMemory)?;
        let start = self.p_pos.checked_sub(bytes).ok_or(AllocError::NoMemory)? & !(align_pow2 - 1);
        if start < self.b_pos {
            return Err(AllocError::NoMemory);
        }
        self.p_pos = start;
        Ok(start)
    }

    fn dealloc_pages(&mut self, _pos: usize, _num_pages: usize) {
        // Early page allocations are permanent by design.
    }

    fn total_pages(&self) -> usize {
        (self.end - self.start) / SIZE
    }
    fn used_pages(&self) -> usize {
        (self.end - self.p_pos) / SIZE
    }
    fn available_pages(&self) -> usize {
        Self::align_up(self.b_pos, SIZE)
            .map(|start| self.p_pos.saturating_sub(start) / SIZE)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_and_pages_never_overlap_and_last_free_rewinds_bytes() {
        let mut a = EarlyAllocator::<4096>::new();
        a.init(0x1000, 0x8000);
        let layout = Layout::from_size_align(13, 64).unwrap();
        let x = a.alloc(layout).unwrap();
        let y = a.alloc(layout).unwrap();
        assert_eq!(x.as_ptr() as usize % 64, 0);
        assert_eq!(y.as_ptr() as usize % 64, 0);
        let page = a.alloc_pages(1, 8192).unwrap();
        assert_eq!(page % 8192, 0);
        assert!(y.as_ptr() as usize + 13 <= page);
        let used = a.used_bytes();
        a.dealloc(x, layout);
        assert_eq!(a.used_bytes(), used);
        a.dealloc(y, layout);
        assert_eq!(a.used_bytes(), 0);
        let reserved = a.used_pages();
        a.dealloc_pages(page, 1);
        assert_eq!(a.used_pages(), reserved);
        assert_eq!(a.total_bytes(), a.available_bytes() + reserved * 4096);
    }

    #[test]
    fn allocation_failure_preserves_state() {
        let mut a = EarlyAllocator::<4096>::new();
        a.init(0x1000, 4096);
        let huge = Layout::from_size_align(8192, 8).unwrap();
        assert!(matches!(a.alloc(huge), Err(AllocError::NoMemory)));
        assert!(matches!(
            a.alloc_pages(usize::MAX, 4096),
            Err(AllocError::NoMemory)
        ));
        assert!(matches!(a.alloc_pages(1, 3), Err(AllocError::InvalidParam)));
        assert_eq!(a.available_bytes(), 4096);
        assert_eq!(a.alloc_pages(1, 4096).unwrap(), 0x1000);
        assert!(matches!(
            a.alloc(Layout::new::<u64>()),
            Err(AllocError::NoMemory)
        ));
    }

    #[test]
    fn only_adjacent_unreserved_memory_can_extend_the_range() {
        let mut a = EarlyAllocator::<4096>::new();
        a.init(0x1000, 4096);
        assert!(matches!(
            a.add_memory(0x1000, 4096),
            Err(AllocError::MemoryOverlap)
        ));
        assert!(matches!(
            a.add_memory(0x3000, 4096),
            Err(AllocError::InvalidParam)
        ));
        a.add_memory(0x2000, 4096).unwrap();
        assert_eq!(a.total_bytes(), 8192);
        a.alloc_pages(1, 4096).unwrap();
        assert!(matches!(
            a.add_memory(0x3000, 4096),
            Err(AllocError::InvalidParam)
        ));
    }
}
