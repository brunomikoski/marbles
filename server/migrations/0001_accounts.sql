create table invites (
	email text primary key collate nocase,
	added_at integer not null default (unixepoch())
);

create table devices (
	id text primary key,
	email text not null collate nocase,
	token_hash text not null unique,
	name text not null default '',
	created_at integer not null,
	seen_at integer not null
);

create index devices_email on devices (email);
