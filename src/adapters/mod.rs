//! Built-in adapters and the optional Xiaohongshu plugin slot.

pub mod base;
pub mod bing;
pub mod x_twitter;
pub mod xhs;
pub mod yahoo;

pub use base::Adapter;
pub use bing::BingAdapter;
pub use x_twitter::XAdapter;
pub use xhs::XhsAdapter;
pub use yahoo::YahooAdapter;
