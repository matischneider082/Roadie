import { Component, type ReactNode } from 'react';
import { reload } from '../../core/reload';
import { Button } from '../controls';

interface Props {
  /** A new value gives the content another chance, e.g. the name of the view. */
  resetKey?: string;
  /** Shown instead of the message, for parts that can simply be missing. */
  fallback?: ReactNode;
  children: ReactNode;
}

/** Keeps a fault in one part of the screen from taking the transport and the sound with it. */
export class Boundary extends Component<Props, { broken: boolean }> {
  override state = { broken: false };

  static getDerivedStateFromError() {
    return { broken: true };
  }

  override componentDidUpdate(before: Props) {
    if (this.state.broken && before.resetKey !== this.props.resetKey) this.setState({ broken: false });
  }

  override render() {
    if (!this.state.broken) return this.props.children;
    if (this.props.fallback !== undefined) return this.props.fallback;
    return (
      <div className="broken" role="alert">
        <h1>This part of the screen stopped working</h1>
        <p>Your song is safe and keeps playing.</p>
        <div className="start-actions">
          <Button size="large" variant="answer" onClick={() => this.setState({ broken: false })}>
            Show it again
          </Button>
          <Button size="large" variant="second" onClick={reload}>
            Reload the app
          </Button>
        </div>
      </div>
    );
  }
}
