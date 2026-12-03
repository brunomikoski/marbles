create table reports (
	id text primary key,
	email text not null collate nocase,
	device text not null,
	kind text not null,
	version text not null default '',
	message text not null default '',
	log text not null default '',
	dump text not null default '',
	created_at integer not null,
	answered_at integer
);

create index reports_created on reports (created_at);
