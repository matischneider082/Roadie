import { useEffect } from 'react';
import { namesOf } from '../../core/ideas';
import { useStudio } from '../../core/react';
import { Icon, Row } from '../controls';
import { askPage } from './state';
import { useAiState } from './useAiState';
import { phaseLine, whoAnswers } from './words';

/** While a wish is under way in Sound design, or something came of it that nobody has seen yet: what, and the way there. */
export function Meanwhile() {
  const { ai } = useStudio();
  const { designer, unseen } = useAiState();
  useEffect(() => {
    ai.watch('news');
    return () => ai.watch(null);
  }, [ai]);
  const sounds = designer?.turns.at(-1)?.reply.sounds;
  const line = !designer
    ? null
    : designer.phase !== 'idle'
      ? phaseLine(designer.phase, whoAnswers(designer), designer.aguiStep)
      : unseen === 'sounds' && sounds
        ? `${namesOf(sounds)} ready`
        : unseen === 'trouble'
          ? 'Your wish could not be answered'
          : null;
  return (
    <div className="roadie-meanwhile" role="status">
      {line && (
        <Row end={<Icon name="right" size={18} />} onClick={() => askPage.set('ask')}>
          {line}
        </Row>
      )}
    </div>
  );
}
