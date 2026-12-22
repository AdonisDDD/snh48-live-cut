// Adapted from biliup v1.3.8. Copyright (c) 2019 ForgQi. See uploader/LICENSE (MIT).
use crate::Stream;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use std::io;
use std::io::{ErrorKind, Read};
use std::pin::Pin;
use std::task::{Context, Poll};

pub mod bilibili;
pub mod credential;
pub mod line;
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "lowercase")]
pub enum Uploader {
    Upos,
}
pub struct VideoStream {
    pub capacity: usize,
    buffer: Vec<u8>,
    pub file: std::fs::File,
}

impl VideoStream {
    pub fn with_capacity(file: std::fs::File, capacity: usize) -> Self {
        VideoStream {
            capacity,
            buffer: vec![0u8; capacity],
            file,
        }
    }

    pub fn read(&mut self) -> io::Result<Option<Bytes>> {
        let mut len = 0;
        if self.buffer.is_empty() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "empty chunk buffer",
            ));
        }
        loop {
            match self.file.read(&mut self.buffer[len..]) {
                Ok(n) => {
                    let (end, done) = crate::chunks::advance(self.buffer.len(), len, n)
                        .ok_or_else(|| {
                            io::Error::new(ErrorKind::InvalidData, "invalid read count")
                        })?;
                    len = end;
                    if done {
                        break;
                    }
                }
                Err(ref e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        if len == 0 {
            Ok(None)
        } else {
            Ok(Some(Bytes::copy_from_slice(&self.buffer[..len])))
        }
    }
}

impl Stream for VideoStream {
    type Item = io::Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match self.read()? {
            None => Poll::Ready(None),
            Some(b) => Poll::Ready(Some(Ok(b))),
        }
    }
}

pub struct VideoFile {
    pub total_size: u64,
    pub file_name: String,
    pub filepath: std::path::PathBuf,
    pub file: std::fs::File,
}

impl VideoFile {
    pub fn new(filepath: &std::path::Path) -> io::Result<Self> {
        let file = std::fs::File::open(filepath)?;
        let total_size = file.metadata()?.len();
        let file_name = filepath
            .file_name()
            .and_then(|file_name| file_name.to_str())
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "the path terminates in .."))?;
        Ok(Self {
            file,
            // capacity: 10485760,
            total_size,
            file_name: file_name.into(),
            filepath: filepath.into(),
        })
    }

    pub fn get_stream(&self, capacity: usize) -> io::Result<VideoStream> {
        if capacity == 0 {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "empty chunk buffer",
            ));
        }
        Ok(VideoStream::with_capacity(self.file.try_clone()?, capacity))
    }
}
