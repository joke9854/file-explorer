//! Measures reading, sorting and filtering a folder: `cargo run --release --example timing <folder>`

use file_explorer::choices::GROUPS;
use file_explorer::groups::{Day, Days};
use file_explorer::listing::{Order, read_folder};
use file_explorer::query::{Query, Scratch};
use std::time::Instant;

fn main() {
    let folder = std::env::args_os().nth(1).expect("give a folder");
    for _ in 0..3 {
        let start = Instant::now();
        let list = read_folder(folder.as_ref(), false, || false)
            .unwrap()
            .unwrap();
        let read = start.elapsed();
        println!("{} items in {read:.1?}", list.len());
        let day = |year, month, day| Day { year, month, day };
        let begins = |d: Day| d.number() as u64 * 864_000_000_000;
        let days = || Days::new(day(2026, 12, 27), begins);
        for (group, name) in GROUPS {
            let mut list = list.clone();
            let order = Order {
                group,
                ..Order::default()
            };
            let start = Instant::now();
            list.sort(
                order,
                &mut |e| e.map_or(vec![], <[u16]>::to_vec),
                &days,
                &Default::default(),
            );
            let (sorted, start) = (start.elapsed(), Instant::now());
            let parts = list.parts().to_vec();
            let one = parts.first().map(|p| p.label.clone());
            let folded = list.folded(one.as_slice()).len();
            let took = start.elapsed();
            println!(
                "groups {name}: {sorted:.1?}, {} groups, {folded} without the first {took:.1?}",
                parts.len()
            );
        }
        let typed: Vec<u16> = "name 77".encode_utf16().collect();
        let (query, mut scratch) = (Query::new(&typed).unwrap(), Scratch::default());
        let start = Instant::now();
        let found = list.filter(|i| query.matches(list.name(i), &mut scratch), || false);
        println!("{} match, {:.1?}", found.unwrap().len(), start.elapsed());
    }
}
