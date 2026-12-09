//! `form.date_field` (Rails' `Tags::DateField`) and
//! `form.collection_check_boxes` (`Tags::CollectionCheckBoxes`, blockless
//! and over its item builder), on real-blog's article form. aboard's
//! `cards/_side`, `lead_times/_period` and `board_settings/_body` reached
//! "form builder method not supported" on both. The expected markup is
//! Rails 8.1.4's, rendered by actionview for the same calls.

use super::emit_and_run;

fn app(fields: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "app/views/articles/_form.html.erb",
            "    <%= form.label :body %>\n",
            &format!("{fields}    <%= form.label :body %>\n"),
        )
        .edit(
            "app/models/article.rb",
            "  validates :title, presence: true\n",
            "  validates :title, presence: true\n\n  def comment_picks\n    comments.map(&:id)\n  end\n",
        )
}

const DATE_FIELDS: &str = concat!(
    "    <%= form.date_field :created_at %>\n",
    "    <%= form.date_field :title, value: article.title, id: \"as_text\" %>\n",
    "    <%= form.date_field :title, value: Date.new(2026, 11, 1), \"aria-label\": \"Due\", id: \"as_date\" %>\n",
    "    <%= form.date_field :title, value: \"2026-01\", id: \"as_literal\" %>\n",
    "    <%= form.date_field :title, value: nil, id: \"as_nil\" %>\n",
);

const DATE_TEST: &str = r##"require "test_helper"

class DateFieldsControllerTest < ActionDispatch::IntegrationTest
  test "each date field writes Rails' value" do
    get edit_article_url(articles(:one))
    assert_response :success
    assert_select "input#article_created_at[type=date][name='article[created_at]']" do |inputs|
      assert_match(/\A\d{4}-\d{2}-\d{2}\z/, inputs.first["value"])
    end
    assert_select "input#as_text[type=date][value='Getting Started with Rails']"
    assert_includes response.body, %(<input value="2026-11-01" aria-label="Due" id="as_date" type="date" name="article[title]" />)
    assert_select "input#as_literal[value='2026-01']"
    assert_select "input#as_nil[value]", count: 0
  end

  test "a new record's date field carries no value" do
    get new_article_url
    assert_response :success
    assert_select "input#article_created_at[type=date]"
    assert_select "input#article_created_at[value]", count: 0
  end
end
"##;

#[test]
fn date_fields_write_rails_value() {
    app(DATE_FIELDS)
        .write("test/controllers/date_fields_controller_test.rb", DATE_TEST)
        .run_test("test/controllers/date_fields_controller_test.rb")
        .assert_passes();
}

const BOXES: &str = concat!(
    "    <div id=\"plain\"><%= form.collection_check_boxes :comment_picks, Comment.order(:commenter), :id, :commenter %></div>\n",
    "    <div id=\"block\"><%= form.collection_check_boxes :comment_picks, Comment.order(:commenter), :id, :commenter do |option| %>\n",
    "      <label class=\"pick\"><%= option.check_box %> <%= option.text %>#<%= option.value %></label>\n",
    "    <% end %></div>\n",
    "    <div id=\"locked\"><%= form.collection_check_boxes :comment_picks, Comment.order(:commenter), :id, :commenter do |option| %>\n",
    "      <% locked = option.object.commenter == \"Bob\" ? { disabled: true, aria: { describedby: \"why\" } } : {} %>\n",
    "      <%= option.check_box(locked) %>\n",
    "    <% end %></div>\n",
);

const BOXES_TEST: &str = r##"require "test_helper"

class CollectionBoxesControllerTest < ActionDispatch::IntegrationTest
  test "the boxes are Rails' markup, checked where the record holds the value" do
    alice = comments(:one)
    bob = comments(:two)
    get edit_article_url(articles(:one))
    assert_response :success
    # real-blog's defaults leave the hidden companion without `autocomplete`, as for `check_box`.
    hidden = %(<input type="hidden" name="article[comment_picks][]" value="" />)
    box = ->(c, checked) { %(<input type="checkbox" value="#{c.id}"#{checked ? ' checked="checked"' : ""} name="article[comment_picks][]" id="article_comment_picks_#{c.id}" />) }
    label = ->(c) { %(<label for="article_comment_picks_#{c.id}">#{c.commenter}</label>) }
    assert_includes response.body, %(<div id="plain">#{hidden}#{box.(alice, true)}#{label.(alice)}#{box.(bob, false)}#{label.(bob)}</div>)
    assert_includes response.body, %(<label class="pick">#{box.(alice, true)} Alice##{alice.id}</label>)
    assert_includes response.body, %(<label class="pick">#{box.(bob, false)} Bob##{bob.id}</label>)
    assert_includes response.body, box.(alice, true)
    assert_includes response.body, %(<input disabled="disabled" aria-describedby="why" type="checkbox" value="#{bob.id}" name="article[comment_picks][]" id="article_comment_picks_#{bob.id}" />)
  end
end
"##;

#[test]
fn collection_check_boxes_render_rails_markup() {
    app(BOXES)
        .write("test/controllers/collection_boxes_controller_test.rb", BOXES_TEST)
        .run_test("test/controllers/collection_boxes_controller_test.rb")
        .assert_passes();
}

#[test]
fn what_the_lowering_does_not_model_is_refused() {
    for field in [
        "<%= form.date_field :title, value: Time.now %>",
        "<%= form.date_field :created_at, min: \"2026-01-01\" %>",
        "<%= form.collection_check_boxes :comment_picks, Comment.all, :id, :commenter, { checked: [1] } %>",
        "<%= form.collection_check_boxes :comment_picks, Comment.all, :id, :commenter do |b| %><%= b.check_box(id: \"x\") %><% end %>",
    ] {
        let errors = app(&format!("    {field}\n")).check_errors();
        assert!(!errors.is_empty(), "{field}: expected a refusal");
    }
}
