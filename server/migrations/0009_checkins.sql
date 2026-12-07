alter table devices add column version text not null default '';

create table checkins (
	email text not null collate nocase,
	day integer not null,
	primary key (email, day)
);

create index checkins_day on checkins (day);
