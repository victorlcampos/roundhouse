//! turbo-rails' frame layout, `layouts/turbo_rails/frame`, named by an
//! app that has no copy of it: Rails finds it in the gem's `app/views`
//! (aboard's `InboxController#batch` and `InboxCardFramesController`).
//! It read as a missing template.

use super::emit_and_run;

#[test]
fn a_render_in_turbo_rails_frame_uses_the_gems_layout() {
    let app = || {
        emit_and_run::real_blog().edit(
            "app/controllers/articles_controller.rb",
            "  def show\n  end\n",
            "  def show\n    render layout: \"turbo_rails/frame\"\n  end\n",
        )
    };
    let errors = app().check_errors();
    assert!(errors.is_empty(), "{errors:?}");
    let test = r#"require "test_helper"

class FrameLayoutControllerTest < ActionDispatch::IntegrationTest
  test "show renders in the frame layout, not the application's" do
    get article_url(articles(:one))
    assert_response :success
    assert_match(/\A<html>\s*<head>/, response.body)
    assert_no_match(/<title>/, response.body)
    assert_includes response.body, articles(:one).title
  end
end
"#;
    app().write("test/controllers/frame_layout_controller_test.rb", test)
        .run_test("test/controllers/frame_layout_controller_test.rb")
        .assert_passes();
}
