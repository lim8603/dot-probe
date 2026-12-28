-- Integration-test database for the fleet ledger suite (TEST_FLEET_DATABASE_URL).
-- Runs as POSTGRES_USER, which therefore owns it. The suite refuses any
-- database whose name does not end in `_test`, so it never writes into the
-- dev database `probe_fleet`.
CREATE DATABASE probe_fleet_test;
