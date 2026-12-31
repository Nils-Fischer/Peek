(** Purely functional FIFO queues, amortised O(1). *)

type 'a t
(** A queue with elements of type ['a]. *)

exception Empty

val empty : 'a t
val is_empty : 'a t -> bool
val length : 'a t -> int

val push : 'a -> 'a t -> 'a t
(** [push x q] adds [x] at the end of [q]. *)

val pop : 'a t -> ('a * 'a t) option
(** [pop q] is [Some (x, rest)], or [None] when [q] is empty. *)

val peek_exn : 'a t -> 'a
(** @raise Empty if the queue is empty. *)

val of_list : 'a list -> 'a t
val to_list : 'a t -> 'a list
val fold : ('acc -> 'a -> 'acc) -> 'acc -> 'a t -> 'acc

module type COMPARABLE = sig
  type t
  val compare : t -> t -> int [@@noalloc]
end
