-- Links to a whole collection: the link opens the collection (its name and description) and every
-- published document in it, including the ones added later. A link points either to a document or to
-- a collection, never both.
ALTER TABLE shares ALTER COLUMN document_id DROP NOT NULL;
ALTER TABLE shares ADD COLUMN collection_id UUID REFERENCES collections(id) ON DELETE CASCADE;
ALTER TABLE shares ADD CONSTRAINT shares_one_target CHECK ((document_id IS NULL) <> (collection_id IS NULL));
CREATE INDEX shares_collection_idx ON shares (collection_id) WHERE revoked_at IS NULL;
