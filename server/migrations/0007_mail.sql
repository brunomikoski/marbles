alter table invites add column seen_at integer;
alter table invites add column mail_token text;
alter table invites add column mail_off integer not null default 0;

update invites set seen_at = (select max(devices.seen_at) from devices where devices.email = invites.email);

create unique index invites_mail_token on invites (mail_token);

create table releases (
	version text primary key,
	notes text not null,
	published_at integer not null
);

create table mailings (
	email text not null collate nocase,
	version text not null,
	kind text not null,
	sent_at integer not null,
	primary key (email, version)
);
