//! Shared-memory frame area owned by the KWin effect and written by this engine.

use std::io::{Error, ErrorKind};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::protocol::{
    MAX_EDGE, SHM_HEADER_SIZE, SHM_MAGIC, SHM_SEQ_OFFSET, SHM_SLOT_COUNT, SHM_SLOT_SIZE,
    SHM_STATE_BLANK, SHM_STATE_FRAME, SHM_TOTAL_SIZE, SHM_VERSION,
};

const OFF_MAGIC: usize = 0;
const OFF_VERSION: usize = 4;
const OFF_WIDTH: usize = 8;
const OFF_HEIGHT: usize = 12;
const OFF_STATE: usize = 16;
const OFF_SLOT_SIZE: usize = 24;
const OFF_SLOT_COUNT: usize = 28;

/// Creates and initializes the shared frame file (used by tests and tools).
pub fn create_shm_file(path: &Path) -> std::io::Result<()> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    file.set_len(SHM_TOTAL_SIZE as u64)?;
    let mut header = [0u8; SHM_HEADER_SIZE];
    header[OFF_MAGIC..OFF_MAGIC + 4].copy_from_slice(&SHM_MAGIC.to_le_bytes());
    header[OFF_VERSION..OFF_VERSION + 4].copy_from_slice(&SHM_VERSION.to_le_bytes());
    header[OFF_STATE..OFF_STATE + 4].copy_from_slice(&SHM_STATE_BLANK.to_le_bytes());
    header[OFF_SLOT_SIZE..OFF_SLOT_SIZE + 4].copy_from_slice(&(SHM_SLOT_SIZE as u32).to_le_bytes());
    header[OFF_SLOT_COUNT..OFF_SLOT_COUNT + 4]
        .copy_from_slice(&(SHM_SLOT_COUNT as u32).to_le_bytes());
    use std::io::{Seek, Write};
    let mut file = file;
    file.seek(std::io::SeekFrom::Start(0))?;
    file.write_all(&header)?;
    Ok(())
}

pub struct SharedFrames {
    base: *mut u8,
    len: usize,
    published_seq: u64,
}

impl std::fmt::Debug for SharedFrames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedFrames")
            .field("len", &self.len)
            .field("published_seq", &self.published_seq)
            .finish()
    }
}

impl SharedFrames {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)?;
        let len = file.metadata()?.len() as usize;
        if len < SHM_TOTAL_SIZE {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "shared frame file is smaller than the protocol layout",
            ));
        }
        // SAFETY: the file descriptor is open and the mapping outlives the
        // `File` handle (the kernel keeps mappings after close).
        let base = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if base == libc::MAP_FAILED {
            return Err(Error::last_os_error());
        }
        let mut frames = Self {
            base: base.cast::<u8>(),
            len,
            published_seq: 0,
        };
        let magic = frames.load_u32(OFF_MAGIC);
        let version = frames.load_u32(OFF_VERSION);
        if magic != SHM_MAGIC || version != SHM_VERSION {
            return Err(Error::new(
                ErrorKind::InvalidData,
                format!("unexpected shared frame header magic=0x{magic:08x} version={version}"),
            ));
        }
        frames.published_seq = frames.load_seq();
        Ok(frames)
    }

    fn load_u32(&self, offset: usize) -> u32 {
        // SAFETY: header offsets are within our mapping and naturally aligned.
        unsafe { self.base.add(offset).cast::<u32>().read() }
    }

    fn store_u32(&mut self, offset: usize, value: u32) {
        // SAFETY: same as `load_u32`.
        unsafe { self.base.add(offset).cast::<u32>().write(value) }
    }

    fn seq_atomic(&self) -> &AtomicU64 {
        // SAFETY: the sequence field is an aligned 64-bit atomic in shared memory.
        unsafe { &*self.base.add(SHM_SEQ_OFFSET).cast::<AtomicU64>() }
    }

    fn load_seq(&self) -> u64 {
        self.seq_atomic().load(Ordering::Acquire)
    }

    /// Copies a tightly packed premultiplied RGBA8 frame into the next slot and
    /// publishes it with a release store on the header sequence number.
    pub fn publish(&mut self, pixels: &[u8], width: u32, height: u32) -> std::io::Result<()> {
        if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "frame dimensions do not fit the shared slot",
            ));
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .unwrap_or(usize::MAX);
        if pixels.len() != expected {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "frame pixel buffer length does not match dimensions",
            ));
        }
        let next = self.published_seq.wrapping_add(1);
        let slot = (next as usize) % SHM_SLOT_COUNT;
        let offset = SHM_HEADER_SIZE + slot * SHM_SLOT_SIZE;
        // SAFETY: slot offsets stay inside the mapping (verified at open) and the
        // source slice length was validated against the slot capacity.
        unsafe {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), self.base.add(offset), pixels.len());
        }
        self.store_u32(OFF_WIDTH, width);
        self.store_u32(OFF_HEIGHT, height);
        self.store_u32(OFF_STATE, SHM_STATE_FRAME);
        self.seq_atomic().store(next, Ordering::Release);
        self.published_seq = next;
        Ok(())
    }

    /// Marks the frame area as blank so a repaint cannot pick up a stale image.
    pub fn mark_blank(&mut self) {
        self.store_u32(OFF_STATE, SHM_STATE_BLANK);
        let next = self.published_seq.wrapping_add(1);
        self.seq_atomic().store(next, Ordering::Release);
        self.published_seq = next;
    }
}

impl Drop for SharedFrames {
    fn drop(&mut self) {
        // SAFETY: unmapping the region obtained in `open`.
        unsafe {
            libc::munmap(self.base.cast::<libc::c_void>(), self.len);
        }
    }
}
