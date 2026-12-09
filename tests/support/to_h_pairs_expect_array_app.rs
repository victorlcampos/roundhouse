//! `to_h` reads the `[key, value]` pair its block answers, and `params.expect(ids: [])` answers the request's
//! scalars. aboard's `CONNECTOR_KINDS.to_h { [ it, public_send(...) ] }` widened the pair to one Array element, so
//! the value's `credentials` read failed on String; `Hash#to_h { |k, v| [nk, nv] }` kept the receiver's types
//! whatever the block answered; and `params.expect(ids: [])` was typed as a String, so `.filter_map` on it failed.
//! Shared by `emit_and_run::to_h_pairs_expect_array` (ruby).

use super::emit_and_run;

pub const TEST: &str = "test/controllers/pairs_controller_test.rb";

const CONTROLLER: &str = r##"class PairsController < ApplicationController
  def show
    by_commenter = Comment.all.to_a.to_h { |comment| [ comment.commenter.to_s, comment ] }
    shouts = by_commenter.map { |name, comment| comment.body.upcase }
    bodies = by_commenter.to_h { |name, comment| [ name.length, comment.body ] }
    lengths = bodies.keys.map { |length| length + 1 }
    render plain: "#{shouts.sort.join(",")}|#{lengths.sort.join(",")}|#{bodies.values.sort.join(",")}"
  end

  def ids
    ids = params.expect(ids: []).filter_map { |id| id.to_i if id.match?(/\A\d+\z/) }
    render plain: ids.sum.to_s
  rescue ActionController::ParameterMissing => e
    render plain: "missing #{e.param}", status: :bad_request
  end
end
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/pairs\", to: \"pairs#show\"\n  get \"/pair_ids\", to: \"pairs#ids\"\n",
        )
        .write("app/controllers/pairs_controller.rb", CONTROLLER)
        .write(
            TEST,
            r#"require "test_helper"

class PairsControllerTest < ActionDispatch::IntegrationTest
  test "to_h keeps the pair its block answers" do
    Comment.delete_all
    article = Article.create!(title: "Pairs", body: "Body long enough.")
    article.comments.create!(commenter: "bea", body: "hello")
    article.comments.create!(commenter: "carlos", body: "hi")
    get "/pairs"
    assert_response :success
    assert_equal "HELLO,HI|4,7|hello,hi", response.body
  end

  test "expect with a scalar list answers the request's scalars" do
    get "/pair_ids", params: { ids: [ "1", "2", "x", "40" ] }
    assert_response :success
    assert_equal "43", response.body
  end

  test "expect with a scalar list refuses a missing, empty or scalar value" do
    get "/pair_ids"
    assert_response :bad_request
    assert_equal "missing ids", response.body
    get "/pair_ids", params: { ids: "5" }
    assert_response :bad_request
    get "/pair_ids", params: { ids: { a: "1" } }
    assert_response :bad_request
    get "/pair_ids", params: { ids: [ "1", { a: "2" } ] }
    assert_response :bad_request
  end
end
"#,
        )
}
