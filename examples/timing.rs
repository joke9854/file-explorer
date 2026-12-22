//! Measures reading, sorting and filtering a folder: `cargo run --release --example timing <folder>`

use file_explorer::listing::{Order, read_folder};
use file_explorer::query::{Query, Scratch};
use std::time::Instant;

fn main() {
    let folder = std::env::args_os().nth(1).expect("give a folder");
    for _ in 0..3 {
        let start = Instant::now();
        let mut list = read_folder(folder.as_ref(), false, || false)
            .unwrap()
            .unwrap();
        let read = start.elapsed();
        let start = Instant::now();
        list.sort(Order::default(), &mut |_| vec![]);
        println!(
            "{} items in {read:.1?}, sorting {:.1?}",
            list.len(),
            start.elapsed()
        );
        let typed: Vec<u16> = "name 77".encode_utf16().collect();
        let (query, mut scratch) = (Query::new(&typed).unwrap(), Scratch::default());
        let start = Instant::now();
        let found = list.filter(|i| query.matches(list.name(i), &mut scratch), || false);
        println!("{} match, {:.1?}", found.unwrap().len(), start.elapsed());
    }
}
