alter table invites add column password text not null default '';
alter table invites add column failed integer not null default 0;
alter table invites add column failed_at integer not null default 0;

create table codes (
	hash text primary key,
	kind text not null,
	email text not null collate nocase,
	challenge text not null default '',
	expires_at integer not null
);

create index codes_email on codes (email);
