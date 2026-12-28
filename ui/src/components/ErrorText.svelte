<script lang="ts">
  import { mCollapse, mError } from '../lib/motion/transitions';

  /**
   * What went wrong with a form or a field, in the place where it went wrong. Every such text is this component, so all
   * of them arrive and leave the same way. Clear the text before each attempt: a second failure then shows as a new one.
   */
  let {
    text,
    id,
    reserve = false,
    small = false,
  }: {
    text: string;
    id?: string;
    /** Keeps the line free while there is no error, so that nothing below it moves. */
    reserve?: boolean;
    small?: boolean;
  } = $props();
</script>

{#if reserve}
  <div {id} class={['error', 'reserve', { small }]} role="alert">
    {#if text}<p in:mError out:mCollapse>{text}</p>{/if}
  </div>
{:else if text}
  <p {id} class={['error', { small }]} role="alert" in:mError={{ gap: true }} out:mCollapse={{ gap: true }}>{text}</p>
{/if}

<style>
  p {
    margin: 0;
  }
  .error {
    /* Its own line where the form is a grid. */
    grid-column: 1 / -1;
    color: var(--danger);
  }
  .reserve {
    min-height: 1.4em;
  }
  .small {
    font-size: 12.5px;
  }
</style>
