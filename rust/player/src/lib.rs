//! Offline playlist import and playback for the first native Kakalist client.
#![forbid(unsafe_code)]
pub mod playback;
pub mod playlist;
pub mod table;

pub mod library;

pub mod search;
pub mod wire;

#[cfg(feature = "native-http")]
pub mod public_browse;
#[cfg(feature = "native-http")]
pub mod search_transport;

#[cfg(feature = "native-http")]
pub mod media_range;

pub mod bounded_playlist;
pub mod queue_edit;

pub mod playlist_edit;
#[cfg(feature = "room-library")]
pub mod room_library;
pub mod transport;

pub mod fcast;
#[cfg(any(feature = "native-http", feature = "room-library"))]
pub mod offline_deck;
pub mod room_sync;
pub mod scrobble_policy;

pub mod private_session;

pub mod recommend;
