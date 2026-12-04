create table sessions (
	token_hash text primary key,
	email text not null collate nocase,
	expires_at integer not null
);

create index sessions_email on sessions (email);

alter table invites add column reset_at integer;
