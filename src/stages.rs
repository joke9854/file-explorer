//! Which thumbnail a worker takes next. What Windows has already comes first, so each one is only
//! looked up at first. What is not there has to be made, which can take a hundred times as long, so
//! only some of the workers may do that at the same time.

/// The place of the next one, which is as near to the end as possible. `known` tells whether one is
/// known to be missing, and `room` whether another one may be made now.
pub fn next<T>(wants: &[T], known: impl Fn(&T) -> bool, room: bool) -> Option<usize> {
    let look = wants.iter().rposition(|w| !known(w));
    look.or_else(|| wants.len().checked_sub(1).filter(|_| room))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looking_comes_before_making() {
        let missing = |w: &i32| *w < 0;
        assert_eq!(next(&[1, 2, -3], missing, true), Some(1));
        assert_eq!(next(&[1, 2, -3], missing, false), Some(1));
        assert_eq!(next(&[-1, -2], missing, true), Some(1));
        assert_eq!(next(&[-1, -2], missing, false), None);
        assert_eq!(next(&[], missing, true), None);
    }
}
