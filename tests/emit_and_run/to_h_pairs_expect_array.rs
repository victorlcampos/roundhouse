use super::to_h_pairs_expect_array_app::{TEST, app};

#[test]
fn to_h_pairs_and_expect_scalar_list_run() {
    app().run_test(TEST).assert_passes();
}
