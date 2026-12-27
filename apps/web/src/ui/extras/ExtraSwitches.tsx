import { Switch } from '../controls';
import { EXTRAS, switchExtra, useExtra, type ExtraName, extraNames } from './extras';
import './extras.css';

/** A switch for every extra, for the Layout panel and for the sheet that phones have instead. */
export function ExtraSwitches() {
  return (
    <div className="extra-switches" role="group" aria-label="Extras">
      {extraNames.map((name) => <One key={name} name={name} />)}
    </div>
  );
}

function One({ name }: { name: ExtraName }) {
  const { label, blurb } = EXTRAS[name];
  return <Switch label={label} detail={blurb} on={useExtra(name)} onChange={(on) => switchExtra(name, on)} />;
}
