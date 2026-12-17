import { Button, Tooltip } from '@mui/material'
import { useEffect, useRef } from 'react'

import { useUpdate } from '@/hooks/use-update'

import {
  UpdateViewer,
  type UpdateViewerRef,
} from '../setting/mods/update-viewer'

const PROMPTED_VERSION_KEY = 'custom-update-prompted-version'

interface Props {
  className?: string
}

export const UpdateButton = (props: Props) => {
  const { className } = props
  const viewerRef = useRef<UpdateViewerRef>(null)

  const { updateInfo } = useUpdate()
  const available = updateInfo?.available
  const version = updateInfo?.version

  useEffect(() => {
    if (!available || !version) return
    if (sessionStorage.getItem(PROMPTED_VERSION_KEY) === version) return
    sessionStorage.setItem(PROMPTED_VERSION_KEY, version)
    viewerRef.current?.open()
  }, [available, version])

  if (!available) return null

  return (
    <>
      <UpdateViewer ref={viewerRef} />

      <Tooltip
        title={`上游已发布 v${updateInfo.version}，点击查看变更（自用分支不会自动下载或覆盖）`}
      >
        <Button
          color="warning"
          variant="contained"
          size="small"
          className={className}
          onClick={() => viewerRef.current?.open()}
        >
          上游新版
        </Button>
      </Tooltip>
    </>
  )
}
