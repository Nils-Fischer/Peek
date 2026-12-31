%% Shared records and macros for the session service.
-ifndef(SESSION_HRL).
-define(SESSION_HRL, true).

-define(DEFAULT_TTL, 3600).          % seconds
-define(LOG(Fmt, Args), logger:info("[session] " ++ Fmt, Args)).

-record(session, {
    id          :: binary(),
    user_id     :: pos_integer(),
    created_at  :: integer(),
    ttl = ?DEFAULT_TTL :: non_neg_integer(),
    data = #{}  :: map()
}).

-type session() :: #session{}.
-export_type([session/0]).

-endif.

-define( clamping(X, Min, Max), max(Min, min(Max, X)) ).
-type session_id() :: binary().
