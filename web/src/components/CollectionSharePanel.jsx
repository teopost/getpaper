import React, { useEffect, useState } from 'react';
import { api } from '../api';
import PublicLink from './PublicLink';
import { t } from '../i18n';

/**
 * Share panel of a collection: one link (/s/…) that opens the collection and every published
 * document in it, including the ones added later. onChange(share): after a change, null without a link.
 */
export default function CollectionSharePanel({ collection, onChange }) {
  const [share, setShare] = useState(undefined);
  useEffect(() => {
    let live = true;
    api('shares.info', { collectionId: collection.id })
      .catch(() => null)
      .then((s) => live && setShare(s));
    return () => {
      live = false;
    };
  }, [collection.id]);
  // until the answer arrives the popover stays invisible (see .share-panel.loading)
  if (share === undefined) return <div className="share-panel loading" />;
  const changed = (s) => {
    setShare(s);
    onChange?.(s);
  };
  return (
    <div className="share-panel">
      <PublicLink
        subject={{ collectionId: collection.id }}
        share={share}
        onChange={changed}
        blocked={collection.sharing === false ? t('Turn on "Public document sharing" in Edit… to share this collection.') : null}
      />
      {share && (
        <div className="muted small">
          {t('Drafts, archived documents and templates are not part of the link. New documents are added as soon as they are published.')}
        </div>
      )}
    </div>
  );
}
