//! What the pages screens show: the page the player carries, and the pages put in each
//! book.
//!
//! The pause menu leads to a screen of the page carried, then to one screen per book
//! listing the pages put in it ([`SceneId::pages`](crate::SceneId::pages)). Each
//! screen shows what the state gives at the time it is shown: the page named by the
//! value of [`Pages::carried`], and the pages of a book whose bits are set in the
//! book's variable.

use serde::{Deserialize, Serialize};

use crate::VariableId;

/// The page carried and the books pages are put in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pages {
    /// The variable whose value is the page carried.
    pub carried: VariableId,
    /// The pages that can be carried, each named by the value `carried` holds while it
    /// is, each value once; any other value is nothing carried.
    pub pages: Vec<Page>,
    /// The books pages are put in, in the order their screens follow the page
    /// carried's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub books: Vec<Book>,
}

/// A page that can be carried.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// The value of [`Pages::carried`] while it is carried, not 0.
    pub value: u16,
    /// Its name, as the screen shows it.
    pub name: String,
}

/// A book pages are put in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    /// Its name, as the screen's heading.
    pub name: String,
    /// The variable that holds the pages put in it, one bit per page.
    pub variable: VariableId,
    /// The pages it takes that the screen lists: at least one.
    pub pages: Vec<BookPage>,
}

/// A page a book takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookPage {
    /// The page's bit in the book's variable: one bit, within those its range needs.
    pub mask: u16,
    /// Its name, as the screen lists it.
    pub name: String,
}
