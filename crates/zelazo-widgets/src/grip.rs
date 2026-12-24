//! A handle dragged along one axis whose place has limits: the divider of a split, the edge of a column.

/// How far the handle moves when the pointer made a step `by` along the axis: `at` is where the pointer is now from the
/// near end of the handle, still in its old place, which is `length` long. While the pointer is beyond a handle that a
/// limit stopped, coming back moves nothing until it is over the handle again.
pub(crate) fn follow(by: f32, at: f32, length: f32) -> f32 {
    if by > 0.0 {
        by.min(at.max(0.0))
    } else {
        by.max((at - length).min(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_on_the_handle_leads_it_and_one_beyond_it_comes_back_first() {
        assert_eq!((follow(5.0, 8.0, 6.0), follow(-5.0, -2.0, 6.0)), (5.0, -5.0));
        assert_eq!((follow(5.0, -40.0, 6.0), follow(-5.0, 40.0, 6.0)), (0.0, 0.0));
        assert_eq!((follow(50.0, 10.0, 6.0), follow(-50.0, -4.0, 6.0)), (10.0, -10.0));
        assert_eq!(follow(0.0, 3.0, 6.0), 0.0);
    }
}
