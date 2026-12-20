use std::{
    borrow::Cow,
    io::{Read, Seek, SeekFrom},
    mem::MaybeUninit,
};

#[rustfmt::skip]
pub trait Deserializer {
    fn pos(&mut self) -> usize;
    fn size(&mut self) -> usize;
    fn advance_by(&mut self, amount: usize);
    fn jump_to(&mut self, pos: usize);
    fn execute_at<T>(&mut self, pos: usize, func: impl FnOnce(&mut Self) -> T) -> T;
    fn read_bytes(&mut self, length: usize) -> Cow<'_, [u8]>;
    fn read_array<const LENGTH: usize>(&mut self) -> [u8; LENGTH];
    fn is_eof(&mut self) -> bool;

    fn read_bool(&mut self) -> bool { self.read_u8() != 0 }
    fn read_u8(&mut self) -> u8 { self.read_array::<1>()[0] }
    fn read_u16_be(&mut self) -> u16 { u16::from_be_bytes(self.read_array()) }
    fn read_u16_le(&mut self) -> u16 { u16::from_le_bytes(self.read_array()) }
    fn read_i16_be(&mut self) -> i16 { i16::from_be_bytes(self.read_array()) }
    fn read_i16_le(&mut self) -> i16 { i16::from_le_bytes(self.read_array()) }
    fn read_u32_be(&mut self) -> u32 { u32::from_be_bytes(self.read_array()) }
    fn read_u32_le(&mut self) -> u32 { u32::from_le_bytes(self.read_array()) }
    fn read_i32_be(&mut self) -> i32 { i32::from_be_bytes(self.read_array()) }
    fn read_i32_le(&mut self) -> i32 { i32::from_le_bytes(self.read_array()) }
    fn read_u64_be(&mut self) -> u64 { u64::from_be_bytes(self.read_array()) }
    fn read_u64_le(&mut self) -> u64 { u64::from_le_bytes(self.read_array()) }
    fn read_i64_be(&mut self) -> i64 { i64::from_be_bytes(self.read_array()) }
    fn read_i64_le(&mut self) -> i64 { i64::from_le_bytes(self.read_array()) }
    fn read_f32_be(&mut self) -> f32 { f32::from_be_bytes(self.read_array()) }
    fn read_f32_le(&mut self) -> f32 { f32::from_le_bytes(self.read_array()) }
    fn read_f64_be(&mut self) -> f64 { f64::from_be_bytes(self.read_array()) }
    fn read_f64_le(&mut self) -> f64 { f64::from_le_bytes(self.read_array()) }
}

pub struct SliceDeserializer<'a> {
    buffer: &'a [u8],
    offset: usize,
}

pub struct ReaderDeserializer<T: Read + Seek> {
    reader: T,
    position: usize,
    size: usize,
}

impl<'a> SliceDeserializer<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            buffer: data,
            offset: 0,
        }
    }

    pub fn read_slice(&mut self, length: usize) -> &'a [u8] {
        let value = &self.buffer[self.offset..self.offset + length];
        self.offset += length;
        value
    }
}

impl<T: Read + Seek> ReaderDeserializer<T> {
    pub fn new(mut reader: T) -> Self {
        let pos = reader.stream_position().unwrap();
        let size = (reader.seek(SeekFrom::End(0)).unwrap() - pos) as usize;
        reader.seek(SeekFrom::Start(pos)).unwrap();

        Self {
            reader,
            position: 0,
            size,
        }
    }
}

impl<'a> Deserializer for SliceDeserializer<'a> {
    fn pos(&mut self) -> usize {
        self.offset
    }

    fn size(&mut self) -> usize {
        self.buffer.len()
    }

    fn advance_by(&mut self, amount: usize) {
        self.offset += amount;
    }

    fn jump_to(&mut self, pos: usize) {
        self.offset = pos;
    }

    fn execute_at<T>(&mut self, pos: usize, func: impl FnOnce(&mut Self) -> T) -> T {
        let offset = self.offset;
        self.jump_to(pos);
        let result = func(self);
        self.jump_to(offset);
        result
    }

    fn read_bytes(&mut self, length: usize) -> Cow<'_, [u8]> {
        let value = &self.buffer[self.offset..self.offset + length];
        self.offset += length;
        Cow::Borrowed(value)
    }

    fn read_array<const LENGTH: usize>(&mut self) -> [u8; LENGTH] {
        let start = self.offset;
        self.offset += LENGTH;
        *as_array(&self.buffer[start..self.offset]).unwrap()
    }

    fn is_eof(&mut self) -> bool {
        self.offset >= self.buffer.len()
    }
}

impl<T: Read + Seek> Deserializer for ReaderDeserializer<T> {
    fn pos(&mut self) -> usize {
        self.position
    }

    fn size(&mut self) -> usize {
        self.size
    }

    fn advance_by(&mut self, amount: usize) {
        self.position += amount;
        self.reader.seek_relative(amount as i64).unwrap();
    }

    fn jump_to(&mut self, pos: usize) {
        let delta = pos as i64 - self.position as i64;
        self.position = pos;
        self.reader.seek(SeekFrom::Current(delta)).unwrap();
    }

    fn execute_at<K>(&mut self, pos: usize, func: impl FnOnce(&mut Self) -> K) -> K {
        let offset = self.reader.stream_position().unwrap();
        self.jump_to(pos);
        let result = func(self);
        self.jump_to(offset as usize);
        result
    }

    fn read_bytes(&mut self, length: usize) -> Cow<'_, [u8]> {
        let mut buf = Vec::with_capacity(length);
        (self.reader.by_ref())
            .take(length as u64)
            .read_to_end(&mut buf)
            .unwrap();
        Cow::Owned(buf)
    }

    fn read_array<const LENGTH: usize>(&mut self) -> [u8; LENGTH] {
        let mut out = MaybeUninit::<[u8; LENGTH]>::uninit();
        let slice = unsafe { out.assume_init_mut() };

        self.reader.read_exact(slice).unwrap();
        self.position += LENGTH;

        unsafe { out.assume_init() }
    }

    fn is_eof(&mut self) -> bool {
        self.pos() >= self.size()
    }
}

const fn as_array<T, const N: usize>(this: &[T]) -> Option<&[T; N]> {
    if this.len() == N {
        let ptr = this.as_ptr() as *const [T; N];
        Some(unsafe { &*ptr })
    } else {
        None
    }
}
