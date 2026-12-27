// Advisory only. Measurements must exclude the pool's own CPU and memory.
export function slots({cores,busy,availableMiB,queued,active,cap,paused,ageSeconds}) {
  if (![cores,busy,availableMiB,queued,active,cap,ageSeconds].every(x=>Number.isFinite(x)&&x>=0)
      || ageSeconds>60 || !Number.isInteger(cores) || typeof paused!=='boolean') return 0;
  const reserve = paused ? 0.4 : 0.75;
  const cpu = Math.floor(cores*(1-reserve)-busy);
  const ram = Math.floor((availableMiB-4096)/1536);
  return Math.max(0,Math.floor(Math.min(cpu,ram,queued+active,cap)));
}
