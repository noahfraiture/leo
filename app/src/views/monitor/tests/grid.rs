use super::Grid;

#[test]
fn a_fifth_camera_changes_two_by_two_to_three_plus_two() {
    let four = Grid::fit(4, 1536, 878);
    let five = Grid::fit(5, 1536, 878);
    assert_eq!(four.columns, 2);
    assert_eq!(five.columns, 3);
    assert!(five.card_width >= 500);
}

#[test]
fn short_windows_can_show_the_same_feeds_in_one_row() {
    let grid = Grid::fit(5, 1536, 440);
    assert_eq!(grid.columns, 5);
}

#[test]
fn equally_large_previews_favor_a_full_last_row() {
    // Both three and four columns are limited by the height of three rows.
    assert_eq!(Grid::fit(9, 1536, 878).columns, 3);
}

#[test]
fn crowded_grids_scroll_instead_of_shrinking_the_controls() {
    let grid = Grid::fit(37, 1000, 650);
    assert_eq!(grid.columns, 3);
    assert!(grid.card_width >= 288);
}

#[test]
fn narrow_windows_use_one_card_across_without_horizontal_overflow() {
    let grid = Grid::fit(5, 250, 720);
    assert_eq!(grid.columns, 1);
    assert_eq!(grid.card_width, 250);
}
