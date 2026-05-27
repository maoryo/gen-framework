import type {ActivationInfo} from '@gen/rpc-types';
import {cloneBytes} from '@gen/signer';

function cloneActivationInfo(activation: ActivationInfo): ActivationInfo {
  return structuredClone(activation);
}

export class TraceOutcome {
  private readonly resultBytesValue: Uint8Array;
  private readonly traceValue: ActivationInfo[];
  private readonly terminalInfoValue: ActivationInfo;

  constructor(
    resultBytes: Uint8Array,
    trace: ActivationInfo[],
    terminalInfo: ActivationInfo,
  ) {
    this.resultBytesValue = cloneBytes(resultBytes);
    this.traceValue = trace.map(cloneActivationInfo);
    this.terminalInfoValue = cloneActivationInfo(terminalInfo);
  }

  get resultBytes(): Uint8Array {
    return cloneBytes(this.resultBytesValue);
  }

  get trace(): ActivationInfo[] {
    return this.traceValue.map(cloneActivationInfo);
  }

  get terminalInfo(): ActivationInfo {
    return cloneActivationInfo(this.terminalInfoValue);
  }

  intoResultBytes(): Uint8Array {
    return cloneBytes(this.resultBytesValue);
  }
}
