-- data_model.md §2.11 — sw_packages
-- BR-SOL-04: reject deployment immediately on signature-verification failure.
CREATE TABLE sw_packages (
    id                 UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    name               VARCHAR(200) NOT NULL,
    version            VARCHAR(50)  NOT NULL,
    target_device_type VARCHAR(100) NOT NULL,
    package_hash       VARCHAR(64)  NOT NULL,
    signature          VARCHAR(128) NOT NULL,
    file_size_bytes    BIGINT,
    storage_path       VARCHAR(500) NOT NULL,
    created_at         TIMESTAMPTZ  NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_sw_packages_hash ON sw_packages (package_hash);
