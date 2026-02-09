//! Transport implementations.

#[cfg(feature = "http")]
mod http_transport;

#[cfg(feature = "http")]
pub use http_transport::HttpTransport;

#[cfg(test)]
mod mock_transport;

#[cfg(test)]
pub use mock_transport::MockTransport;

#[cfg(test)]
pub use mock_transport::RecordedCall;
