# Elixir script: seed the development database.
alias MyApp.{Repo, Accounts.User, Blog.Post}

defmodule Seeds do
  @moduledoc "Idempotent seed data for development."

  @users [
    %{name: "Ana", email: "ana@example.com", admin: true},
    %{name: "Ben", email: "ben@example.com", admin: false}
  ]

  def run do
    Enum.each(@users, &upsert_user/1)
    IO.puts("seeded #{length(@users)} users")
  end

  defp upsert_user(%{email: email} = attrs) do
    case Repo.get_by(User, email: email) do
      nil -> attrs |> User.changeset() |> Repo.insert!()
      user -> user
    end
    |> then(fn user -> create_post(user, "Hello from #{user.name}") end)
  end

  defp create_post(%User{id: id}, title) when is_binary(title) do
    %Post{author_id: id, title: title, body: ~s(Written on #{Date.utc_today()})}
    |> Repo.insert!(on_conflict: :nothing)
  end
end

Seeds.run()

@tag :tmp_dir
test "interpolates path", %{tmp_dir: dir} do
  assert File.exists?("#{dir}/mix.exs") == false
end
