-- Schema version 8 of the library cache: the mark "sending" of a row of the queue of writes (see WriteQueue).
-- sending_since: milliseconds since 1 January 1970 at which the queue began to send the row. NULL when the row is not in flight.
--   The queue sets it before it sends a play and clears it when the call fails. When the program stops while it is set, the next run
--   cannot know if the server took the play, and it drops the row (see WriteQueue::dropUnanswered).

ALTER TABLE write_queue ADD COLUMN sending_since INTEGER;
