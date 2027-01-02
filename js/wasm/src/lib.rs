//! The engine as WebAssembly. `js/lib/core.js` is the only caller.
//!
//! One call: `input(size)` gives a place to write, JavaScript fills it with UTF-8, then `parse`
//! or `clean` runs, and the answer is `output_size()` bytes at `output()`.
use engast::{Document, OffsetUnit, Options};
use std::cell::RefCell;

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

fn document(bytes: &[u8], speech: u32) -> Document {
    Options::default().speech(speech != 0).parse(String::from_utf8_lossy(bytes))
}

fn take_input() -> Vec<u8> {
    INPUT.with(RefCell::take)
}

fn answer(text: String) {
    OUTPUT.with(|out| out.replace(text));
}

/// Make room for this many bytes, and drop the last answer.
#[no_mangle]
pub extern "C" fn input(size: usize) -> *mut u8 {
    answer(String::new());
    INPUT.with(|i| {
        let mut i = i.borrow_mut();
        *i = vec![0; size];
        i.as_mut_ptr()
    })
}

/// Parse the input. The answer is the clean text followed by the JSON. Returns where the JSON
/// starts.
#[no_mangle]
pub extern "C" fn parse(speech: u32) -> usize {
    let doc = document(&take_input(), speech);
    let mut out = doc.clean();
    let start = out.len();
    out += &doc.to_json(OffsetUnit::Utf16);
    answer(out);
    start
}

/// The text without some marks. The last `marks` bytes of the input say for each mark if it
/// goes (1) or stays (0), and the text is before them.
#[no_mangle]
pub extern "C" fn clean(speech: u32, marks: usize) {
    let input = take_input();
    let (text, drop) = input.split_at(input.len().saturating_sub(marks));
    let mut drop = drop.iter();
    answer(document(text, speech).clean_where(|_| drop.next() == Some(&1)));
}

#[no_mangle]
pub extern "C" fn output() -> *const u8 {
    OUTPUT.with(|out| out.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn output_size() -> usize {
    OUTPUT.with(|out| out.borrow().len())
}
