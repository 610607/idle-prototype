  const art=__SIX_ART__
  const attach=async(native,roster,pixels)=>{
    const portraits=companyPortraits(await pixels(__SIX_PORTRAITS__),__SIX_CATALOG__,dresser,compose)
    return companyRig(native,roster,art,Skeleton48.solve,paint48,portraits)
  }
  attach.cast=art.cast
  return attach
